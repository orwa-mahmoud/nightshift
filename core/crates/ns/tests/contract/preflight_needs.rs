//! `ns preflight-needs` reads tonight's open items as the shell does: every category, ticked and
//! stopped boxes skipped, work orders under any heading, owner patterns old and new, a pattern
//! `grep -E` refuses, policy verdicts, both formats, and the usage errors.

use nightshift_domain::{decision, record};

use crate::support::{compare_writes, compare_writes_named, native, project_args, Fixture};

const TEMPLATE: &str =
    include_str!("../../../../../plugins/nightshift/config/nightshift-rules-template.json");

const LIST: &str = "# Punch List — night\n\n## Shift contract\n\n- Run `sudo` never.\n\n## Items\n\n- [x] **1. Done.** Ran sudo make install.\n- [ ] **2. Containers.** <!-- id: aa11 -->\n  - Run `docker compose up -d` and `npm install -g pnpm`.\n- [-] **3. Stopped.** brew install jq\n- [ ] **4. Plain\tword \u{1}item.**\n  - Done when: tests pass.\n## Notes\n\nsudo here is not an item.\n";

const ORDERS: &str = "# Work orders\n\n## Work order\n\n- [ ] Start the db with systemctl start postgresql\n\n## Another\n\n- [ ] gh auth login then ship\n- [x] sudo reboot\n";

/// The template with its elevation block replaced by `elevation`.
fn rules(f: &Fixture, elevation: &str) {
    let start = TEMPLATE
        .find("  \"elevation\": {")
        .expect("an elevation block");
    let end = start + TEMPLATE[start..].find("\n  },\n").expect("its end") + 6;
    let text = format!(
        "{}  \"elevation\": {elevation},\n{}",
        &TEMPLATE[..start],
        &TEMPLATE[end..]
    );
    f.file("rules.json", &text);
}

fn site(f: &Fixture) {
    f.file("state-version", "4\n");
    f.file("shifts/night/punch-list.md", LIST);
    f.file("staging/work-orders.md", ORDERS);
}

#[test]
fn preflight_needs_reads_the_open_items_as_the_shell_does() {
    let night = |name: &str, build: &dyn Fn(&Fixture), rest: &'static [&'static str]| {
        compare_writes_named(
            "preflight-needs",
            name,
            Some("night"),
            build,
            project_args(rest),
            &str::to_owned,
        );
    };
    for rest in [&[][..], &["--json"][..], &["--json", "--text"][..]] {
        night("pn-plain", &site, rest);
    }
    compare_writes("preflight-needs", "pn-unnamed", site, project_args(&[]));
    let owner = |f: &Fixture| {
        site(f);
        rules(
            f,
            r#"{"sudo": {"policy": "allow"}, "containers": {"policy": "deny", "pattern": "compose[[:space:]]+up"}, "global-packages": {"policy": "deny"}, "daemons": {"policy": "deny", "pattern": "postgres"}}"#,
        );
    };
    for rest in [&[][..], &["--json"][..]] {
        night("pn-owner", &owner, rest);
    }
    let broken = |f: &Fixture| {
        site(f);
        rules(
            f,
            r#"{"daemons": {"policy": "deny", "pattern": "(unclosed"}}"#,
        );
    };
    for rest in [&[][..], &["--json"][..]] {
        night("pn-broken", &broken, rest);
    }
    let exact = |f: &Fixture| {
        site(f);
        f.file(
            "shifts/night/runtime/shift-policy.json",
            r#"{"schemaVersion":1,"shiftId":"0123456789abcdef","createdAt":"2026-12-12T00:00:00Z","source":"composition","verificationLevel":"final","toolingPolicy":"existing-tools","allowances":[{"category":"containers","scope":"exact-plan","provenance":"one-shift","plan":{"workTarget":"/w","digest":"0000000000000000000000000000000000000000000000000000000000000000","commands":["docker run x"]}}],"shift":{"hours":2,"copyIn":[]}}"#,
        );
    };
    night("pn-exact", &exact, &[]);
    compare_writes("preflight-needs", "pn-empty", |_| {}, project_args(&[]));
    compare_writes(
        "preflight-needs",
        "pn-orders-only",
        |f| f.file("work-orders.md", ORDERS),
        project_args(&["--json"]),
    );
}

#[test]
fn preflight_needs_refuses_as_the_shell_refuses() {
    compare_writes(
        "preflight-needs",
        "pn-bogus",
        site,
        project_args(&["--bogus"]),
    );
    compare_writes(
        "preflight-needs",
        "pn-help",
        site,
        project_args(&["--help"]),
    );
    compare_writes("preflight-needs", "pn-no-value", site, |_| {
        vec!["--project".to_owned()]
    });
    compare_writes(
        "preflight-needs",
        "pn-bad-link",
        |f| f.file(".nightshift-link", "relative/path\n"),
        project_args(&[]),
    );
    compare_writes("preflight-needs", "pn-no-project", site, |p| {
        vec![
            "--project".to_owned(),
            p.join("missing").display().to_string(),
        ]
    });
}

/// Start parks each item the rules leave without a permission, under that item and in words the
/// owner can read. A second start adds nothing, also once the owner answered or the list changed.
#[test]
fn park_needs_parks_an_item_once_under_its_own_name() {
    let f = Fixture::new("pn-park");
    f.file("state-version", "4\n");
    rules(&f, r#"{"containers": {"policy": "deny"}}"#);
    let list = |plain: u8, docker: u8| {
        f.file("shifts/night/punch-list.md", &format!("# Punch List — night\n\n## Items\n\n- [ ] **{plain}. Tidy the notes.** <!-- id: aa11 -->\n- [ ] **{docker}. Start the \"orders\" stack.** <!-- id: bb22 -->\n  - Run `docker compose up -d`.\n"));
    };
    let park = |added: usize| {
        let (out, err, code) = native(&f, "park-needs", &["--shift", "night"]);
        assert_eq!(code, 0, "{out}{err}");
        assert!(
            out.ends_with(&format!("park-needs: added {added}\n")),
            "{out}{err}"
        );
    };
    list(1, 2);
    park(1);
    let folder = f.project.join(".nightshift/shifts/night/inbox/decisions");
    let files: Vec<std::path::PathBuf> = std::fs::read_dir(&folder)
        .expect("the decisions")
        .map(|e| e.expect("an entry").path())
        .collect();
    let [file] = files.as_slice() else {
        panic!("one item, one decision: {files:?}");
    };
    let text = std::fs::read_to_string(file).expect("the decision reads");
    assert_eq!(
        record::get(&text, "item"),
        "Item 2 — Start the \"orders\" stack.",
        "{text}"
    );
    assert!(!text.contains("id: bb22"), "{text}");
    park(0);

    let id = decision::file_id(&file.file_name().expect("a name").to_string_lossy())
        .expect("the decision's id");
    let (out, err, code) = native(&f, "decide", &[&id, "reject", "--by", "Ana"]);
    assert_eq!(code, 0, "{out}{err}");
    park(0);
    list(2, 3);
    park(0);
}
