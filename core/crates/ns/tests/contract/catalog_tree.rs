//! Catalogs are trees: an entry's key is its path, the same in the shipped folder, the user
//! folder and the project's; an entry replaces the one at the same path; a top-level entry still
//! loads; a key the catalog does not hold falls back to the nearest entry above it; and
//! `ns migrate-state` moves a top-level owner entry into the folder it matches and names one it
//! cannot place.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::support::{execute, Fixture};

pub const GATE: &str = "\n## Detect\n\nMatch: stack\nRun the project tests.\n";

/// A plugin root, a user folder and a project, each with a gates catalog to fill.
pub struct Trees {
    pub fixture: Fixture,
    pub plugin: PathBuf,
    pub user: PathBuf,
}

impl Trees {
    pub fn new(name: &str) -> Self {
        let fixture = Fixture::new(name);
        fixture.file("state-version", "5\n");
        let plugin = fixture.project.join("plugin");
        let user = fixture.project.join("user-config");
        fs::create_dir_all(plugin.join("skills/nightshift/references/compose/gates"))
            .expect("the shipped gates folder");
        Self {
            fixture,
            plugin,
            user,
        }
    }

    fn write(path: &Path, text: &str) {
        fs::create_dir_all(path.parent().expect("a file has a folder")).expect("the folder");
        crate::support::write_record(path, text).expect("the file is written");
    }

    pub fn shipped(&self, rel: &str, text: &str) {
        Self::write(
            &self
                .plugin
                .join("skills/nightshift/references/compose/gates")
                .join(rel),
            text,
        );
    }

    pub fn personal(&self, rel: &str, text: &str) {
        Self::write(&self.user_gates().join(rel), text);
    }

    pub fn project(&self, rel: &str, text: &str) {
        self.fixture.file(&format!("catalogs/gates/{rel}"), text);
    }

    pub fn user_gates(&self) -> PathBuf {
        self.user.join("nightshift/catalogs/gates")
    }

    pub fn project_gates(&self) -> PathBuf {
        self.fixture.project.join(".nightshift/catalogs/gates")
    }

    /// Run `ns` with this fixture's plugin root and user folder on every platform's variable.
    pub fn ns(&self, args: &[&str]) -> (String, String, i32) {
        self.ns_from(&self.plugin, args)
    }

    /// As [`Self::ns`], with another plugin root.
    pub fn ns_from(&self, plugin: &Path, args: &[&str]) -> (String, String, i32) {
        let mut command = Command::new(env!("CARGO_BIN_EXE_ns"));
        command
            .args(args)
            .arg("--project")
            .arg(&self.fixture.project)
            .current_dir(&self.fixture.project)
            .env("NIGHTSHIFT_PLUGIN_ROOT", plugin)
            .env("XDG_CONFIG_HOME", &self.user)
            .env("APPDATA", &self.user)
            .env("HOME", self.fixture.project.join(".home"))
            .env("USERPROFILE", self.fixture.project.join(".home"))
            .env_remove("NIGHTSHIFT_SHIFT")
            .env_remove("CLAUDE_PROJECT_DIR")
            .env_remove("CODEX_PROJECT_DIR");
        execute(command, None)
    }

    pub fn gates(&self, rest: &[&str]) -> (String, String, i32) {
        let mut args = vec!["catalog-index", "--catalog", "gates"];
        args.extend(rest);
        self.ns(&args)
    }
}

/// The index as `(key, title, source, replaced)` rows.
fn rows(out: &str) -> Vec<(String, String, String, String)> {
    out.lines()
        .map(|l| {
            let c: Vec<&str> = l.split('\t').collect();
            (c[0].into(), c[1].into(), c[3].into(), c[4].into())
        })
        .collect()
}

fn row(key: &str, title: &str, source: &str, replaced: &str) -> (String, String, String, String) {
    (key.into(), title.into(), source.into(), replaced.into())
}

#[test]
fn nested_entries_load_by_path_and_replace_the_one_at_the_same_path() {
    let t = Trees::new("tree-load");
    t.shipped("languages/README.md", "# Languages — one folder each\n");
    t.shipped(
        "languages/php/general.md",
        &format!("# PHP — shipped{GATE}"),
    );
    t.shipped(
        "languages/php/laravel.md",
        &format!("# Laravel — shipped{GATE}"),
    );
    t.shipped("languages/go.md", &format!("# Go — shipped{GATE}"));
    t.personal("languages/go.md", &format!("# Go — mine{GATE}"));
    t.personal("languages/README.md", "# My languages\n");
    t.project(
        "languages/php/laravel/general.md",
        &format!("# Laravel — the team's{GATE}"),
    );
    t.project(
        "languages/php/laravel/octane.md",
        &format!("# Octane{GATE}"),
    );
    t.project("house.md", &format!("# House rules{GATE}"));
    t.project("languages/Bad/x.md", &format!("# Hidden{GATE}"));

    let (out, err, code) = t.gates(&[]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(
        rows(&out),
        [
            row("house", "House rules", "project", ""),
            row("languages/go", "Go", "user", "plugin"),
            row("languages/php", "PHP", "plugin", ""),
            row("languages/php/laravel", "Laravel", "project", "plugin"),
            row("languages/php/laravel/octane", "Octane", "project", ""),
        ]
    );
    assert!(err.contains("malformed folder name"), "{err}");

    let (out, _, code) = t.gates(&["--path", "languages/php/laravel"]);
    assert_eq!(code, 0);
    assert_eq!(
        PathBuf::from(out.trim_end()),
        PathBuf::from(crate::support::spelled(
            &t.project_gates()
                .join("languages/php/laravel/general.md")
                .display()
                .to_string()
        ))
    );

    let (out, _, code) = t.gates(&["--groups"]);
    assert_eq!(code, 0);
    let groups: Vec<Vec<&str>> = out.lines().map(|l| l.split('\t').collect()).collect();
    assert_eq!(
        groups,
        [
            vec!["languages", "My languages", "", "user"],
            vec!["languages/php", "php", "", "plugin"],
            vec!["languages/php/laravel", "laravel", "", "project"],
        ]
    );
}

#[test]
fn a_laravel_project_resolves_to_the_laravel_gate_and_to_php_without_it() {
    let t = Trees::new("tree-resolve");
    t.shipped("languages/php/general.md", &format!("# PHP{GATE}"));
    t.shipped("languages/ruby/rails.md", &format!("# Rails{GATE}"));
    t.shipped("frameworks/rails.md", &format!("# Rails too{GATE}"));

    let key = |out: &str| out.split('\t').next().unwrap_or_default().to_owned();
    let (out, err, code) = t.gates(&["--resolve", "php/laravel"]);
    assert_eq!((key(&out).as_str(), code), ("languages/php", 0), "{err}");

    t.shipped("languages/php/laravel.md", &format!("# Laravel{GATE}"));
    let (out, err, code) = t.gates(&["--resolve", "php/laravel"]);
    assert_eq!(
        (key(&out).as_str(), code),
        ("languages/php/laravel", 0),
        "{err}"
    );

    let (out, err, code) = t.gates(&["--resolve", "elixir/phoenix"]);
    assert_eq!((out.as_str(), code), ("", 2), "{err}");
    let (_, err, code) = t.gates(&["--path", "rails"]);
    assert_eq!(code, 2);
    assert!(
        err.contains("frameworks/rails, languages/ruby/rails"),
        "{err}"
    );
    let (_, _, code) = t.gates(&["--path", "php/laravel/missing"]);
    assert_eq!(code, 2, "--path names one entry and never falls back");
}

#[test]
fn a_top_level_owner_entry_still_loads_and_answers_to_its_name() {
    let t = Trees::new("tree-flat");
    t.shipped(
        "languages/php/general.md",
        &format!("# PHP — shipped{GATE}"),
    );
    t.shipped("make.md", &format!("# Make — shipped{GATE}"));
    t.project("php.md", &format!("# PHP — mine{GATE}"));
    t.project("make.md", &format!("# Make — mine{GATE}"));

    let (out, err, code) = t.gates(&[]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(
        rows(&out),
        [
            row("languages/php", "PHP", "plugin", ""),
            row("make", "Make", "project", "plugin"),
            row("php", "PHP", "project", ""),
        ]
    );
    let (out, _, code) = t.gates(&["--path", "php"]);
    assert_eq!(code, 0);
    assert!(
        out.trim_end().ends_with("catalogs/gates/php.md"),
        "the top-level entry answers to its own name: {out}"
    );
}

#[test]
fn migrate_state_moves_a_top_level_gate_into_its_folder_and_names_one_it_cannot_place() {
    let t = Trees::new("tree-migrate");
    t.fixture
        .file("shifts/night/punch-list.md", "# Punch List — night\n");
    t.shipped("languages/README.md", "# Languages\n");
    t.shipped(
        "languages/php/general.md",
        &format!("# PHP — shipped{GATE}"),
    );
    t.shipped("infrastructure/README.md", "# Infrastructure\n");
    t.shipped("make.md", &format!("# Make — shipped{GATE}"));
    t.project("php.md", &format!("# PHP — the team's{GATE}"));
    t.project("oddball.md", &format!("# Oddball{GATE}"));
    t.project("make.md", &format!("# Make — the team's{GATE}"));
    t.personal(
        "terraform.md",
        &format!("# Infrastructure — terraform{GATE}"),
    );

    let (out, err, code) = t.ns(&["migrate-state"]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(
        out.contains("sort      catalogs/gates/php.md -> catalogs/gates/languages/php/general.md"),
        "{out}"
    );
    assert!(
        out.contains("catalogs/gates/oddball.md stays at the top of the gates catalog"),
        "{out}"
    );
    assert!(
        !out.contains("make.md"),
        "a replacement stays unnamed: {out}"
    );
    assert!(
        t.project_gates().join("php.md").is_file(),
        "a preview moves nothing"
    );

    let (out, err, code) = t.ns(&["migrate-state", "--apply"]);
    assert_eq!(code, 0, "{out}{err}");
    let moved = t.project_gates().join("languages/php/general.md");
    assert_eq!(
        crate::support::read_record(&moved).expect("the gate moved"),
        format!("# PHP — the team's{GATE}")
    );
    assert!(!t.project_gates().join("php.md").exists());
    assert!(t.project_gates().join("oddball.md").is_file());
    assert!(t.project_gates().join("make.md").is_file());
    assert!(
        t.user_gates().join("infrastructure/terraform.md").is_file(),
        "the person's entry moves into the folder its title names"
    );
    assert!(!t.user_gates().join("terraform.md").exists());

    let (index, err, code) = t.gates(&[]);
    assert_eq!(code, 0, "{err}");
    assert!(
        rows(&index).contains(&row("languages/php", "PHP", "project", "plugin")),
        "the moved gate replaces the shipped one: {index}"
    );

    let (again, err, code) = t.ns(&["migrate-state", "--apply"]);
    assert_eq!(code, 0, "{again}{err}");
    assert!(
        !again.contains("sort "),
        "a second run moves nothing: {again}"
    );
}
