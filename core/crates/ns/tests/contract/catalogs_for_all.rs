//! The catalogs are one set for every project: the ready-made entries of the newest copy installed,
//! the person's own, and the folders and templates they name once. What a project keeps for itself is
//! its own, and a migration takes out what only repeats the shared set.

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::support::{clean, execute, json_path};

const GATE: &str = "\n## Detect\n\nMatch: stack\nRun the project tests.\n";

fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().expect("a file has a folder")).expect("the folder");
    fs::write(path, text).expect("the file is written");
}

fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// A computer with a user folder, projects on its list and copies of the plugin.
struct Computer {
    root: PathBuf,
}

impl Drop for Computer {
    fn drop(&mut self) {
        clean(&self.root);
    }
}

impl Computer {
    fn new(name: &str) -> Self {
        nightshift_application::connect(nightshift_infra::adapters());
        let root = std::env::temp_dir().join(format!("ns-for-all-{name}-{}", std::process::id()));
        clean(&root);
        fs::create_dir_all(&root).expect("the folder");
        let root = fs::canonicalize(&root).expect("the folder resolves");
        Self { root }
    }

    /// A copy of the plugin at `version` whose Go stack says `says`.
    fn plugin(&self, version: &str, says: &str) -> PathBuf {
        let at = self.root.join("plugins").join(version);
        write(
            &at.join(".claude-plugin/plugin.json"),
            &format!("{{\"name\":\"nightshift\",\"version\":\"{version}\"}}\n"),
        );
        let references = at.join("skills/nightshift/references");
        write(
            &references.join("compose/gates/languages/go.md"),
            &format!("# Go — {says}\n{GATE}"),
        );
        write(
            &references.join("templates/gates-stack.md"),
            &format!("# Template of {version}\n{GATE}"),
        );
        at
    }

    /// Projects that have records, each on the person's list.
    fn projects(&self, names: &[&str]) -> Vec<PathBuf> {
        let all: Vec<PathBuf> = names.iter().map(|n| self.root.join(n)).collect();
        let mut list = String::from("# Projects\n\n");
        for project in &all {
            write(&project.join(".nightshift/state-version"), "5\n");
            writeln!(list, "{}", project.display()).unwrap();
        }
        write(&self.user("projects.md"), &list);
        all
    }

    fn user(&self, rel: &str) -> PathBuf {
        self.root.join("user/nightshift").join(rel)
    }

    fn ns(&self, plugin: &Path, args: &[&str]) -> (String, String, i32) {
        let mut command = Command::new(env!("CARGO_BIN_EXE_ns"));
        command
            .args(args)
            .current_dir(&self.root)
            .env("NIGHTSHIFT_PLUGIN_ROOT", plugin)
            .env("XDG_CONFIG_HOME", self.root.join("user"))
            .env("APPDATA", self.root.join("user"))
            .env("HOME", self.root.join("home"))
            .env("USERPROFILE", self.root.join("home"))
            .env_remove("NIGHTSHIFT_SHIFT")
            .env_remove("CLAUDE_PROJECT_DIR")
            .env_remove("CODEX_PROJECT_DIR");
        execute(command, None)
    }

    fn done(&self, plugin: &Path, args: &[&str]) -> String {
        let (out, err, code) = self.ns(plugin, args);
        assert_eq!(code, 0, "ns {args:?}: {out}{err}");
        out
    }

    /// The gates `project` reads through `plugin`: each key with its title's words.
    fn gates(&self, plugin: &Path, project: &Path) -> Vec<(String, String)> {
        let project = project.display().to_string();
        self.done(
            plugin,
            &["catalog-index", "--catalog", "gates", "--project", &project],
        )
        .lines()
        .map(|l| {
            let cells: Vec<&str> = l.split('\t').collect();
            (cells[0].to_owned(), cells[2].to_owned())
        })
        .collect()
    }

    fn says(&self, plugin: &Path, project: &Path, key: &str) -> Option<String> {
        self.gates(plugin, project)
            .into_iter()
            .find(|(k, _)| k == key)
            .map(|(_, says)| says)
    }

    fn migrate(&self, plugin: &Path, project: &Path, rest: &[&str]) -> String {
        let project = project.display().to_string();
        self.done(
            plugin,
            &[&["migrate-state", "--project", &project], rest].concat(),
        )
    }
}

fn rules(project: &Path, text: &str) {
    write(&project.join(".nightshift/rules.json"), text);
}

fn own(project: &Path, key: &str) -> PathBuf {
    project.join(format!(".nightshift/catalogs/gates/{key}.md"))
}

#[test]
fn copies_on_different_versions_read_the_entries_of_the_newest() {
    let c = Computer::new("versions");
    let (old, new) = (
        c.plugin("1.0.0", "the old one"),
        c.plugin("1.1.0", "the new one"),
    );
    let mine = c.user("catalogs/gates/mine.md");
    write(&mine, &format!("# Mine — my own\n{GATE}"));
    let fresh = c.root.join("fresh");
    fs::create_dir_all(&fresh).expect("the project's folder");
    let at = fresh.display().to_string();

    c.done(&new, &["scaffold", "--project", &at]);
    assert_eq!(
        c.says(&old, &fresh, "languages/go").as_deref(),
        Some("the new one")
    );
    assert_eq!(
        c.says(&new, &fresh, "languages/go").as_deref(),
        Some("the new one")
    );
    let template = ["catalog-index", "--catalog", "gates", "--template"];
    assert!(read(Path::new(c.done(&old, &template).trim())).contains("1.1.0"));

    // The older copy never puts its own back, and nobody's own entries move.
    c.done(&old, &["scaffold", "--project", &at]);
    assert_eq!(
        c.says(&old, &fresh, "languages/go").as_deref(),
        Some("the new one")
    );
    assert_eq!(c.says(&old, &fresh, "mine").as_deref(), Some("my own"));
    assert!(
        !fresh.join(".nightshift/catalogs/gates").exists(),
        "the project holds no copy"
    );

    let newest = c.plugin("1.2.0", "the newest one");
    c.done(&newest, &["scaffold", "--project", &at]);
    assert_eq!(
        c.says(&old, &fresh, "languages/go").as_deref(),
        Some("the newest one")
    );
    assert_eq!(read(&mine), format!("# Mine — my own\n{GATE}"));
}

#[test]
fn a_folder_and_a_template_set_once_are_read_in_every_project() {
    let c = Computer::new("folders");
    let plugin = c.plugin("1.0.0", "shipped");
    let projects = c.projects(&["harbor", "orchard"]);
    let (common, earlier) = (c.root.join("common"), c.root.join("earlier"));
    write(&common.join("zig.md"), &format!("# Zig — common\n{GATE}"));
    write(&common.join("both.md"), &format!("# Both — common\n{GATE}"));
    write(
        &earlier.join("both.md"),
        &format!("# Both — earlier\n{GATE}"),
    );
    write(&c.root.join("mine.md"), "# My template\n");
    rules(
        &projects[1],
        &format!(
            "{{\"catalogs\":{{\"gates\":{{\"paths\":[\"{}\"]}}}}}}\n",
            json_path(&earlier)
        ),
    );
    let set = |action: &str, from: &Path| {
        c.ns(
            &plugin,
            &[
                "catalog",
                action,
                "--catalog",
                "gates",
                "--from",
                &from.display().to_string(),
            ],
        )
    };
    assert_eq!(set("add-folder", &common).2, 0);
    assert_eq!(set("template", &c.root.join("mine.md")).2, 0);
    for project in &projects {
        assert_eq!(c.says(&plugin, project, "zig").as_deref(), Some("common"));
    }
    assert_eq!(
        c.says(&plugin, &projects[0], "both").as_deref(),
        Some("common")
    );
    assert_eq!(
        c.says(&plugin, &projects[1], "both").as_deref(),
        Some("earlier")
    );
    let at = projects[0].display().to_string();
    let template = [
        "catalog-index",
        "--catalog",
        "gates",
        "--template",
        "--project",
        &at,
    ];
    assert_eq!(
        read(Path::new(c.done(&plugin, &template).trim())),
        "# My template\n"
    );

    // A folder only one project could follow, one that is not there and one named twice are refused.
    for (action, from) in [
        ("add-folder", PathBuf::from("entries")),
        ("add-folder", c.root.join("nowhere")),
        ("add-folder", common.clone()),
    ] {
        assert_eq!(set(action, &from).2, 1, "{}", from.display());
    }
    assert_eq!(set("drop-folder", &earlier).2, 2);
    assert_eq!(set("drop-folder", &common).2, 0);
    assert_eq!(c.says(&plugin, &projects[0], "zig"), None);
    assert!(common.join("zig.md").is_file(), "the folder itself stays");
}

#[test]
fn a_migration_takes_out_copies_and_keeps_every_other_word() {
    let c = Computer::new("copies");
    let plugin = c.plugin("1.0.0", "shipped");
    let p = c.projects(&["harbor", "orchard", "quay"]);
    let go = format!("# Go — shipped\n{GATE}");
    let shared = format!("# Rust — ours\n{GATE}");
    let other = format!("# Rust — only here\n{GATE}");
    write(&own(&p[0], "languages/go"), &go);
    write(&own(&p[0], "rust"), &shared);
    write(&own(&p[1], "rust"), &shared);
    write(&own(&p[2], "rust"), &other);
    write(&own(&p[0], "alone"), &format!("# Alone — mine\n{GATE}"));

    let before = c.migrate(&plugin, &p[0], &[]);
    assert!(
        before.contains("languages/go") && before.contains("rust"),
        "{before}"
    );
    assert!(own(&p[0], "rust").is_file(), "a preview changes nothing");
    assert!(!c.user("catalogs/gates/rust.md").exists());

    c.migrate(&plugin, &p[0], &["--apply"]);
    assert_eq!(read(&c.user("catalogs/gates/rust.md")), shared);
    assert!(!own(&p[0], "rust").exists() && !own(&p[0], "languages").exists());
    assert!(
        own(&p[0], "alone").is_file(),
        "an entry of the project alone is no copy"
    );
    assert!(
        own(&p[1], "rust").is_file(),
        "another project is not touched"
    );
    for project in &p[..2] {
        assert_eq!(c.says(&plugin, project, "rust").as_deref(), Some("ours"));
    }
    let again = c.migrate(&plugin, &p[0], &["--apply"]);
    assert!(again.contains("nothing to do"), "{again}");

    c.migrate(&plugin, &p[1], &["--apply"]);
    assert!(!own(&p[1], "rust").exists());
    let differs = c.migrate(&plugin, &p[2], &["--apply"]);
    assert!(differs.contains("rust"), "{differs}");
    assert_eq!(read(&own(&p[2], "rust")), other);
}

#[test]
fn folders_move_to_every_project_only_when_the_projects_agree() {
    let c = Computer::new("settings");
    let plugin = c.plugin("1.0.0", "shipped");
    let p = c.projects(&["harbor", "orchard", "quay"]);
    let (common, other) = (c.root.join("common"), c.root.join("other"));
    write(&common.join("zig.md"), &format!("# Zig — common\n{GATE}"));
    write(&other.join("ada.md"), &format!("# Ada — other\n{GATE}"));
    write(
        &p[2].join("entries/own.md"),
        &format!("# Own — inside\n{GATE}"),
    );
    let names = |catalog: &str, folder: &str| {
        format!("{{\"catalogs\":{{\"{catalog}\":{{\"paths\":[\"{folder}\"]}}}}}}\n")
    };
    let set = |project: &Path, catalog: &str, folder: &Path| {
        rules(project, &names(catalog, &json_path(folder)));
    };
    set(&p[0], "gates", &common);
    set(&p[1], "gates", &other);
    let differ = c.migrate(&plugin, &p[0], &["--apply"]);
    assert!(differ.contains("common"), "{differ}");
    assert!(!c.user("catalogs/settings.json").exists());
    assert_eq!(c.says(&plugin, &p[0], "zig").as_deref(), Some("common"));

    set(&p[1], "gates", &common);
    rules(&p[2], &names("evidence", "entries"));
    c.migrate(&plugin, &p[0], &["--apply"]);
    for project in &p {
        assert_eq!(c.says(&plugin, project, "zig").as_deref(), Some("common"));
    }
    assert!(!read(&p[0].join(".nightshift/rules.json")).contains("common"));
    c.migrate(&plugin, &p[1], &["--apply"]);
    assert!(!read(&p[1].join(".nightshift/rules.json")).contains("common"));

    // A folder inside a project leads nowhere from another, so it stays that project's.
    c.migrate(&plugin, &p[2], &["--apply"]);
    assert!(read(&p[2].join(".nightshift/rules.json")).contains("entries"));
}

#[test]
fn a_copy_git_brings_to_a_team_goes_only_when_it_is_picked() {
    let c = Computer::new("team");
    let plugin = c.plugin("1.0.0", "shipped");
    let p = c.projects(&["harbor"]);
    write(
        &own(&p[0], "languages/go"),
        &format!("# Go — shipped\n{GATE}"),
    );
    write(
        &p[0].join(".nightshift/.gitignore"),
        "*\n!*/\n!.gitignore\n!catalogs/**\n",
    );
    let git = Command::new("git")
        .args(["init", "-q"])
        .current_dir(&p[0])
        .status()
        .expect("git runs");
    assert!(git.success());

    let kept = c.migrate(&plugin, &p[0], &["--apply"]);
    assert!(own(&p[0], "languages/go").is_file(), "{kept}");
    assert!(kept.contains("gates/languages/go"), "it is named: {kept}");
    c.migrate(
        &plugin,
        &p[0],
        &["--team-copy", "gates/languages/go", "--apply"],
    );
    assert!(!own(&p[0], "languages/go").exists());
    assert_eq!(
        c.says(&plugin, &p[0], "languages/go").as_deref(),
        Some("shipped")
    );
}

#[test]
fn a_copy_git_tracks_already_stays_until_it_is_picked_also_with_no_ignore_rules() {
    let c = Computer::new("tracked");
    let plugin = c.plugin("1.0.0", "shipped");
    let p = c.projects(&["harbor"]);
    let copy = own(&p[0], "languages/go");
    write(&copy, &format!("# Go — shipped\n{GATE}"));
    for step in [&["init", "-q"][..], &["add", ".nightshift/catalogs"][..]] {
        let git = Command::new("git").args(step).current_dir(&p[0]).status();
        assert!(git.expect("git runs").success());
    }

    let kept = c.migrate(&plugin, &p[0], &["--apply"]);
    assert!(copy.is_file(), "{kept}");
    assert!(kept.contains("gates/languages/go"), "it is named: {kept}");
}
