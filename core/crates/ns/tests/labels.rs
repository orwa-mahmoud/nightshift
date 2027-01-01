//! Priorities and tags through `ns catalog`: a person adds one between two others, renames one and
//! removes one, and what each label is for is read from the catalog in that order.

use std::path::{Path, PathBuf};
use std::process::Command;

/// A project with Nightshift in it and a person's own folder, both empty.
struct Place {
    root: PathBuf,
}

impl Place {
    fn new(name: &str) -> Self {
        let root =
            std::env::temp_dir().join(format!("nightshift-labels-{name}-{}", std::process::id()));
        if root.exists() {
            std::fs::remove_dir_all(&root).unwrap();
        }
        std::fs::create_dir_all(root.join("project/.nightshift")).unwrap();
        std::fs::write(root.join("project/.nightshift/state-version"), "3\n").unwrap();
        Self { root }
    }

    fn project(&self) -> PathBuf {
        self.root.join("project")
    }

    /// `ns <args>` for this project and person: its exit code, output and errors.
    fn ns(&self, args: &[&str]) -> (i32, String, String) {
        let plugin = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../plugins/nightshift");
        let out = Command::new(env!("CARGO_BIN_EXE_ns"))
            .args(args)
            .arg("--plugin-root")
            .arg(plugin)
            .arg("--project")
            .arg(self.project())
            .env("HOME", &self.root)
            .env("USERPROFILE", &self.root)
            .env("XDG_CONFIG_HOME", self.root.join("config"))
            .env("APPDATA", self.root.join("config"))
            .env_remove("CLAUDE_PROJECT_DIR")
            .env_remove("NIGHTSHIFT_SHIFT")
            .output()
            .unwrap();
        (
            out.status.code().unwrap_or(-1),
            String::from_utf8(out.stdout).unwrap(),
            String::from_utf8(out.stderr).unwrap(),
        )
    }

    fn done(&self, args: &[&str]) -> String {
        let (code, out, err) = self.ns(args);
        assert_eq!(code, 0, "{args:?}: {out}{err}");
        out
    }

    /// The labels of a catalog as an agent reads them: key, name and when to use it.
    fn labels(&self, catalog: &str) -> Vec<(String, String, String)> {
        self.done(&["catalog-index", "--catalog", catalog])
            .lines()
            .map(|l| {
                let c: Vec<&str> = l.split('\t').collect();
                (c[0].to_owned(), c[1].to_owned(), c[2].to_owned())
            })
            .collect()
    }

    fn keys(&self, catalog: &str) -> Vec<String> {
        self.labels(catalog).into_iter().map(|l| l.0).collect()
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

#[test]
fn the_shipped_priorities_come_most_urgent_first_and_say_when_to_use_each() {
    let place = Place::new("shipped");
    assert_eq!(
        place.keys("priorities"),
        ["critical", "high", "medium", "low"]
    );
    for (key, name, when) in place
        .labels("priorities")
        .iter()
        .chain(&place.labels("tags"))
    {
        assert!(
            !name.is_empty() && !when.is_empty(),
            "{key} says too little"
        );
    }
}

#[test]
fn a_person_adds_one_between_two_renames_one_and_takes_one_away() {
    let place = Place::new("shaped");
    let draft = place.root.join("draft.md");
    std::fs::write(
        &draft,
        "# Soon\n\n## When to use it\n\nBefore the next release.\n",
    )
    .unwrap();
    let file = draft.to_str().unwrap();
    let edit = |action: &str, rest: &[&str]| {
        let mut args = vec!["catalog", action, "--catalog", "priorities"];
        args.extend_from_slice(rest);
        place.done(&args)
    };
    edit(
        "save",
        &["--key", "soon", "--from", file, "--set", "color=#ff8800"],
    );
    assert_eq!(
        place.keys("priorities"),
        ["critical", "high", "medium", "low", "soon"],
        "a new one waits at the end until it is placed"
    );
    edit("order", &["--keys", "critical,high,soon,medium,low"]);
    assert_eq!(
        place.keys("priorities"),
        ["critical", "high", "soon", "medium", "low"]
    );

    // A rename changes the name people read; the key that records hold stays.
    let high = place.done(&["catalog-index", "--catalog", "priorities", "--path", "high"]);
    edit(
        "save",
        &["--key", "high", "--from", high.trim(), "--title", "Urgent"],
    );
    let renamed = place.labels("priorities");
    assert_eq!(
        (renamed[1].0.as_str(), renamed[1].1.as_str()),
        ("high", "Urgent")
    );

    edit("hide", &["--key", "medium"]);
    assert_eq!(
        place.keys("priorities"),
        ["critical", "high", "soon", "low"]
    );

    edit("order", &["--keys", ""]);
    edit("show", &["--key", "medium"]);
    assert_eq!(
        place.keys("priorities"),
        ["critical", "high", "medium", "low", "soon"],
        "with the order gone, the shipped one is in force again"
    );
}

#[test]
fn a_persons_own_order_gives_way_to_the_teams() {
    let place = Place::new("whose");
    let order = |scope: &str, keys: &str| {
        place.done(&[
            "catalog",
            "order",
            "--catalog",
            "tags",
            "--for",
            scope,
            "--keys",
            keys,
        ]);
    };
    order("me", "docs,bug");
    assert_eq!(place.keys("tags")[..2], ["docs", "bug"]);
    order("team", "security");
    assert_eq!(place.keys("tags"), ["security", "bug", "design", "docs"]);
}

#[test]
fn a_color_that_is_none_and_an_order_that_names_nothing_are_refused_and_write_nothing() {
    let place = Place::new("refused");
    let draft = place.root.join("draft.md");
    std::fs::write(&draft, "# Odd\n\nColor: 12 px\n").unwrap();
    let (code, out, _) = place.ns(&[
        "catalog",
        "save",
        "--catalog",
        "tags",
        "--key",
        "odd",
        "--from",
        draft.to_str().unwrap(),
    ]);
    assert_eq!(code, 3);
    assert!(out.contains("problem\t3\tinvalid color"), "{out}");
    let (code, _, err) = place.ns(&[
        "catalog",
        "order",
        "--catalog",
        "priorities",
        "--keys",
        "high,nowhere",
    ]);
    assert_eq!(code, 2);
    assert!(
        err.contains("there is no entry named nowhere; entries: "),
        "{err}"
    );
    let (code, out, _) = place.ns(&["catalog", "order", "--catalog", "gates", "--keys", "rust"]);
    assert_eq!(code, 1);
    assert!(out.contains("keeps its own order"), "{out}");
    assert!(!place.project().join(".nightshift/catalogs").exists());
}
