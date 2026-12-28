//! `ns catalog` shapes a catalog's own folders: the team's in the project and the person's in
//! their user folder. It never writes the shipped catalog, checks a text before saving it, and
//! hides for one scope without touching the other.

use std::fs;
use std::path::Path;

use crate::catalog_tree::{Trees, GATE};
use crate::support::spelled;

fn shape(t: &Trees, rest: &[&str]) -> (String, String, i32) {
    let mut args = vec!["catalog", rest[0], "--catalog", "gates"];
    args.extend(&rest[1..]);
    t.ns(&args)
}

fn keys(t: &Trees) -> Vec<(String, String)> {
    let (out, _, code) = t.gates(&[]);
    assert_eq!(code, 0, "{out}");
    out.lines()
        .map(|l| {
            let c: Vec<&str> = l.split('\t').collect();
            (c[0].to_owned(), c[3].to_owned())
        })
        .collect()
}

fn pair(key: &str, source: &str) -> (String, String) {
    (key.to_owned(), source.to_owned())
}

fn stock(name: &str) -> Trees {
    let t = Trees::new(name);
    t.shipped("languages/README.md", "# Languages — one folder each\n");
    t.shipped("languages/go.md", &format!("# Go — shipped{GATE}"));
    t.shipped("languages/php.md", &format!("# PHP — shipped{GATE}"));
    t
}

#[test]
fn a_shipped_entry_is_copied_into_the_teams_folder_and_moved_there() {
    let t = stock("shape-copy");
    let (out, err, code) = shape(&t, &["copy", "--key", "languages/go"]);
    assert_eq!(code, 0, "{out}{err}");
    let copied = t.project_gates().join("languages/go.md");
    assert_eq!(
        spelled(out.trim()),
        spelled(&format!("wrote {}", copied.display()))
    );
    assert_eq!(
        fs::read_to_string(&copied).expect("the copy"),
        format!("# Go — shipped{GATE}")
    );
    assert!(keys(&t).contains(&pair("languages/go", "project")));
    // A second copy does not write over the team's entry.
    let (_, err, code) = shape(&t, &["copy", "--key", "languages/go"]);
    assert_eq!(code, 1, "{err}");
    assert!(err.contains("is already there"), "{err}");

    let (out, err, code) = shape(
        &t,
        &["move", "--key", "languages/go", "--to", "compiled/golang"],
    );
    assert_eq!(code, 0, "{out}{err}");
    assert!(!copied.exists());
    assert!(t.project_gates().join("compiled/golang.md").is_file());
    let now = keys(&t);
    assert!(now.contains(&pair("compiled/golang", "project")), "{now:?}");
    // The shipped entry was never the team's to move: it is in force again at its own key.
    assert!(now.contains(&pair("languages/go", "plugin")), "{now:?}");
    assert!(t
        .plugin
        .join("skills/nightshift/references/compose/gates/languages/go.md")
        .is_file());

    let (_, err, code) = shape(&t, &["move", "--key", "languages/php", "--to", "php"]);
    assert_eq!(
        code, 2,
        "a shipped entry is not in the team's folder: {err}"
    );
}

#[test]
fn a_folder_is_made_named_renamed_and_removed_only_when_empty() {
    let t = stock("shape-folder");
    let (out, err, code) = shape(
        &t,
        &[
            "folder",
            "--key",
            "house",
            "--title",
            "House rules",
            "--description",
            "ours",
        ],
    );
    assert_eq!(code, 0, "{out}{err}");
    let (groups, _, _) = t.gates(&["--groups"]);
    assert!(
        groups.contains("house\tHouse rules\tours\tproject"),
        "{groups}"
    );
    let (_, err, code) = shape(&t, &["new", "--key", "house/lint"]);
    assert_eq!(code, 1, "the bare fixture ships no template: {err}");
    t.project("house/lint.md", &format!("# Lint — ours{GATE}"));

    let (out, err, code) = shape(
        &t,
        &["move", "--folder", "--key", "house", "--to", "team/rules"],
    );
    assert_eq!(code, 0, "{out}{err}");
    assert!(t.project_gates().join("team/rules/lint.md").is_file());
    assert!(t.project_gates().join("team/rules/README.md").is_file());
    let (_, err, code) = shape(
        &t,
        &["move", "--folder", "--key", "team", "--to", "team/inner"],
    );
    assert_eq!(code, 1, "{err}");

    let (_, err, code) = shape(&t, &["delete", "--folder", "--key", "team/rules"]);
    assert_eq!(code, 1, "{err}");
    assert!(err.contains("still holds"), "{err}");
    let (_, _, code) = shape(&t, &["delete", "--key", "team/rules/lint"]);
    assert_eq!(code, 0);
    let (out, err, code) = shape(&t, &["delete", "--folder", "--key", "team/rules"]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(!t.project_gates().join("team/rules").exists());
}

#[test]
fn hiding_for_the_person_leaves_the_teams_view_as_it_was() {
    let t = stock("shape-hide");
    let (out, err, code) = shape(&t, &["hide", "--for", "me", "--key", "languages/go"]);
    assert_eq!(code, 0, "{out}{err}");
    assert_eq!(out.trim(), "hidden languages/go me");
    assert_eq!(
        fs::read_to_string(t.user_gates().join(".hidden")).expect("the person's list"),
        "languages/go\n"
    );
    assert!(!t.project_gates().join(".hidden").exists());
    assert_eq!(keys(&t), vec![pair("languages/php", "plugin")]);
    // A teammate, with another user folder, still sees both.
    let other = t.fixture.project.join("teammate-config");
    let teammate = {
        let mut command = std::process::Command::new(env!("CARGO_BIN_EXE_ns"));
        command
            .args(["catalog-index", "--catalog", "gates", "--project"])
            .arg(&t.fixture.project)
            .env("NIGHTSHIFT_PLUGIN_ROOT", &t.plugin)
            .env("XDG_CONFIG_HOME", &other)
            .env("APPDATA", &other)
            .env_remove("NIGHTSHIFT_SHIFT");
        crate::support::execute(command, None).0
    };
    assert_eq!(teammate.lines().count(), 2, "{teammate}");
    // The entry is still there to name, and can be shown again.
    let (path, _, code) = t.gates(&["--path", "languages/go"]);
    assert_eq!(code, 0, "{path}");
    let (out, _, code) = shape(&t, &["show", "--for", "me", "--key", "languages/go"]);
    assert_eq!((out.trim(), code), ("shown languages/go me", 0));
    assert!(!t.user_gates().join(".hidden").exists());
    assert_eq!(keys(&t).len(), 2);

    // For the team, a folder's key hides everything under it.
    let (_, _, code) = shape(&t, &["hide", "--key", "languages"]);
    assert_eq!(code, 0);
    assert_eq!(
        fs::read_to_string(t.project_gates().join(".hidden")).expect("the team's list"),
        "languages\n"
    );
    let (listed, _, _) = t.gates(&[]);
    assert_eq!(listed, "", "every entry is under the hidden folder");
    // An entry in it stays hidden until the folder is shown, and the answer names the folder.
    let (out, err, code) = shape(&t, &["show", "--key", "languages/go"]);
    assert_ne!(code, 0, "{out}");
    assert!(err.contains("show languages"), "{err}");
    let (_, _, code) = shape(&t, &["show", "--key", "languages"]);
    assert_eq!((code, keys(&t).len()), (0, 2));
}

#[test]
fn an_edit_is_checked_before_it_is_saved() {
    let t = stock("shape-save");
    t.project("languages/go.md", &format!("# Go — the team's{GATE}"));
    let file = t.project_gates().join("languages/go.md");
    let draft = t.fixture.project.join("draft.md");
    fs::write(&draft, "# Go — broken\n\n## Detect\n\nMatch: sometimes\n").expect("the draft");
    let from = draft.display().to_string();
    let (out, err, code) = shape(&t, &["save", "--key", "languages/go", "--from", &from]);
    assert_eq!(code, 3, "{out}{err}");
    assert_eq!(
        out.trim(),
        "problem\t5\tinvalid match: it is stack, plugin or fallback"
    );
    assert_eq!(
        fs::read_to_string(&file).expect("the entry"),
        format!("# Go — the team's{GATE}"),
        "a text that fails is not written"
    );

    fs::write(&draft, "# Go\nMatch: stack\n").expect("a stack without any checks");
    let (out, err, code) = t.gates(&["--check-draft", &from]);
    assert_eq!(code, 1, "{out}{err}");
    assert!(err.contains(&spelled(&from)), "{err}");
    let (out, err, code) = shape(&t, &["save", "--key", "languages/go", "--from", &from]);
    assert_eq!(code, 3, "{out}{err}");
    assert_eq!(
        fs::read_to_string(&file).expect("the entry"),
        format!("# Go — the team's{GATE}")
    );

    fs::write(&draft, format!("# Go — edited{GATE}\nMore.\n")).expect("the draft");
    let (out, err, code) = shape(
        &t,
        &[
            "save",
            "--key",
            "languages/go",
            "--from",
            &from,
            "--title",
            "Golang",
            "--set",
            "match=plugin",
        ],
    );
    assert_eq!(code, 0, "{out}{err}");
    assert_eq!(
        spelled(out.trim()),
        spelled(&format!("wrote {}", file.display()))
    );
    assert_eq!(
        fs::read_to_string(&file).expect("the entry"),
        "# Golang — edited\n## Detect\n\nMatch: plugin\nRun the project tests.\n\nMore.\n"
    );
    let (_, err, code) = shape(
        &t,
        &[
            "save",
            "--key",
            "languages/go",
            "--from",
            &from,
            "--set",
            "ending=finite",
        ],
    );
    assert_eq!(code, 1, "{err}");
    assert!(err.contains("reads no ending"), "{err}");
}

#[test]
fn deleting_removes_the_teams_entry_and_never_a_shipped_one() {
    let t = stock("shape-delete");
    t.project("languages/go.md", &format!("# Go — the team's{GATE}"));
    assert!(keys(&t).contains(&pair("languages/go", "project")));
    let (out, err, code) = shape(&t, &["delete", "--key", "languages/go"]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(!t.project_gates().join("languages/go.md").exists());
    assert!(keys(&t).contains(&pair("languages/go", "plugin")));

    let shipped = t
        .plugin
        .join("skills/nightshift/references/compose/gates/languages/php.md");
    let (_, err, code) = shape(&t, &["delete", "--key", "languages/php"]);
    assert_eq!(code, 2, "{err}");
    assert!(shipped.is_file());
    let (_, _, code) = shape(&t, &["hide", "--key", "languages/php"]);
    assert_eq!(code, 0);
    assert!(shipped.is_file());
    assert!(!keys(&t).contains(&pair("languages/php", "plugin")));
}

#[test]
fn hiding_a_key_no_entry_has_says_so_with_the_entries_there_are() {
    let t = stock("shape-hide-nothing");
    let (out, err, code) = shape(&t, &["hide", "--key", "langauges/go"]);
    assert_eq!((out.trim(), code), ("hidden langauges/go team", 0));
    assert!(err.contains("no entry named langauges/go"), "{err}");
    assert!(err.contains("languages/go"), "{err}");
    let (_, err, _) = shape(&t, &["hide", "--key", "languages"]);
    assert_eq!(err, "", "a folder's key hides its entries");
}

#[test]
fn a_key_cannot_leave_the_folder() {
    let t = stock("shape-keys");
    for key in ["../escape", "/abs", "Languages/Go", "languages/general"] {
        let (_, err, code) = shape(&t, &["folder", "--key", key]);
        assert_eq!(code, 1, "{key}: {err}");
        let (_, _, code) = shape(&t, &["hide", "--key", key]);
        assert_eq!(code, 1, "{key}");
    }
    assert!(!t.project_gates().exists());
}

#[test]
fn a_shift_entrys_ready_item_goes_into_a_plan_and_a_new_entry_starts_from_the_template() {
    let t = Trees::new("shape-use");
    let real = nightshift_application::system::fs::resolved(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../plugins/nightshift"),
    )
    .expect("the plugin");
    t.fixture.file(
        "catalogs/shifts/house/tidy.md",
        "# Tidy — finite — clear the bench\n\n## When to use\n\nAfter a release.\n\n## Item\n\n```text\n- [ ] **Tidy the bench.**\n  - Verify: `make test`\n```\n",
    );
    let (out, err, code) = t.ns_from(
        &real,
        &[
            "catalog",
            "use",
            "--key",
            "house/tidy",
            "--plan",
            "Spring clean",
        ],
    );
    assert_eq!(code, 0, "{out}{err}");
    let words: Vec<&str> = out.split_whitespace().collect();
    assert_eq!(words[0], "added");
    let plan =
        crate::support::read_record(out.trim().splitn(3, ' ').nth(2).expect("the plan file"))
            .expect("the plan");
    assert!(
        plan.contains(&format!(
            "- [ ] **Tidy the bench.** <!-- id: {} -->\n  - Verify: `make test`\n",
            words[1]
        )),
        "{plan}"
    );
    let (_, err, code) = t.ns_from(
        &real,
        &[
            "catalog",
            "use",
            "--catalog",
            "gates",
            "--key",
            "languages/go",
            "--plan",
            "Spring clean",
        ],
    );
    assert_eq!(code, 1, "{err}");

    let (out, err, code) = t.ns_from(
        &real,
        &["catalog", "new", "--for", "me", "--key", "house/polish"],
    );
    assert_eq!(code, 0, "{out}{err}");
    let made = t.user.join("nightshift/catalogs/shifts/house/polish.md");
    assert_eq!(
        fs::read_to_string(&made).expect("the new entry"),
        fs::read_to_string(real.join("skills/nightshift/references/templates/shift-entry.md"))
            .expect("the template")
    );

    let (out, err, code) = t.ns_from(
        &real,
        &[
            "catalog",
            "new",
            "--for",
            "me",
            "--key",
            "house/doors",
            "--title",
            "My door photos",
        ],
    );
    assert_eq!(code, 0, "{out}{err}");
    let named = fs::read_to_string(t.user.join("nightshift/catalogs/shifts/house/doors.md"))
        .expect("the titled entry");
    assert!(named.starts_with("# My door photos — "), "{named}");
}

/// A copy of a template says in its first line what it was made from; an entry started from it is
/// no copy of that file and does not repeat it.
#[test]
fn a_new_entry_leaves_out_the_line_that_says_what_its_template_was_made_from() {
    let t = stock("shape-marked");
    let own = format!("# My gate — ours{GATE}");
    let marker = format!(
        "<!-- nightshift-template: skills/nightshift/references/templates/gate-entry.md 0.62.1 {} -->",
        "a".repeat(64)
    );
    t.fixture
        .file("settings/gate.md", &format!("{marker}\n{own}"));
    t.fixture.file(
        "rules.json",
        r#"{"catalogs": {"gates": {"template": ".nightshift/settings/gate.md"}}}"#,
    );
    let (out, err, code) = shape(&t, &["new", "--key", "house/lint"]);
    assert_eq!(code, 0, "{out}{err}");
    let made = t.project_gates().join("house/lint.md");
    assert_eq!(fs::read_to_string(made).expect("the entry"), own);
}
