//! `ns agents` answers and writes as the shell does: the project defaults, setting a role's host,
//! model and effort (and each refusal), and an item's Builder, Review and Fallback lines read and
//! set in a run's punch list or a plan.

use std::path::Path;

use crate::persons_app::Person;
use crate::support::{compare_writes, native, Fixture};

fn rules() -> String {
    let template = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../plugins/nightshift/config/nightshift-rules-template.json");
    std::fs::read_to_string(template).expect("the rules template reads")
}

const LIST: &str = "# Punch List — night\n\n## Items\n\n- [ ] **1. One.** <!-- id: aa11 -->\n  - Worker: claude\n  - Done when: it works.\n- [ ] **2. Two.** <!-- id: bb22 -->\n";

fn site(f: &Fixture) {
    f.file("state-version", "5\n");
    f.file("rules.json", &rules());
    f.file("shifts/night/punch-list.md", LIST);
    f.file("plans/later/punch-list.md", LIST);
}

fn args(project: &Path, rest: &[&str]) -> Vec<String> {
    let mut a = vec!["--project".to_owned(), project.display().to_string()];
    a.extend(rest.iter().map(|s| (*s).to_owned()));
    a
}

#[test]
fn project_defaults_read_and_set_as_the_shell_does() {
    let cases: [(&str, &[&str]); 9] = [
        ("roles", &[]),
        (
            "set-builder",
            &[
                "--role", "builder", "--host", "cursor", "--model", "grok", "--effort", "xhigh",
            ],
        ),
        ("clear-model", &["--role", "coordinator", "--model", ""]),
        ("effort-alone", &["--role", "reviewer", "--effort", "high"]),
        ("unknown-host", &["--role", "builder", "--host", "vim"]),
        ("bad-model", &["--role", "builder", "--model", "-x"]),
        ("bad-role", &["--role", "boss", "--host", "claude"]),
        ("nothing-named", &["--role", "builder"]),
        ("unknown-flag", &["--colour", "red"]),
    ];
    for (name, rest) in cases {
        compare_writes("agents", &format!("agents-{name}"), site, |p| args(p, rest));
    }
}

#[test]
fn a_default_is_not_changed_while_a_shift_is_armed() {
    compare_writes(
        "agents",
        "agents-armed",
        |f| {
            site(f);
            f.file("shifts/night/runtime/.shift-armed", "");
        },
        |p| args(p, &["--role", "builder", "--host", "codex"]),
    );
}

#[test]
fn an_items_lines_read_and_set_as_the_shell_does() {
    let cases: [(&str, &[&str]); 11] = [
        ("read", &["--shift", "night", "--item", "aa11"]),
        ("read-plan", &["--plan", "later", "--item", "bb22"]),
        (
            "set-all",
            &[
                "--shift",
                "night",
                "--item",
                "bb22",
                "--builder",
                "cursor model grok effort xhigh",
                "--review",
                "none",
                "--fallback",
                "cursor model a then claude",
            ],
        ),
        (
            "replace-remove",
            &[
                "--shift",
                "night",
                "--item",
                "aa11",
                "--builder",
                "",
                "--review",
                "codex model gpt",
            ],
        ),
        (
            "set-plan",
            &["--plan", "later", "--item", "aa11", "--builder", "codex"],
        ),
        (
            "bad-builder",
            &["--shift", "night", "--item", "aa11", "--builder", "none"],
        ),
        (
            "bad-fallback",
            &[
                "--shift",
                "night",
                "--item",
                "aa11",
                "--fallback",
                "claude effort high",
            ],
        ),
        ("no-item", &["--shift", "night", "--item", "zz99"]),
        ("bad-id", &["--shift", "night", "--item", "AA-1"]),
        ("no-run", &["--shift", "day", "--item", "aa11"]),
        (
            "both",
            &["--shift", "night", "--plan", "later", "--item", "aa11"],
        ),
    ];
    for (name, rest) in cases {
        compare_writes("agents", &format!("agents-item-{name}"), site, |p| {
            args(p, rest)
        });
    }
}

/// What `ns <verb>` says on the project, and its exit status.
fn ns(f: &Fixture, verb: &str, rest: &[&str]) -> (String, i32) {
    let project = f.project.display().to_string();
    let (out, err, code) = native(f, verb, &[&["--project", &project], rest].concat());
    (out + &err, code)
}

/// An agent the project adds takes the place of a Builder and a Reviewer as a host does. It cannot
/// coordinate, and it takes no model.
#[test]
fn an_agent_the_project_adds_is_a_default_for_the_roles_it_can_take() {
    let f = Fixture::new("agents-added");
    site(&f);
    f.file(
        "rules.json",
        "{\"agents\": {\"custom\": {\"echoer\": {\"command\": \"echo {prompt} {workdir}\"}}}}\n",
    );
    let set = |role: &str, rest: [&str; 2]| {
        let [flag, value] = rest;
        ns(&f, "agents", &["--role", role, flag, value])
    };
    for role in ["builder", "reviewer"] {
        let (said, code) = set(role, ["--host", "echoer"]);
        assert_eq!(code, 0, "{said}");
        assert!(said.contains(&format!("role {role} host echoer")), "{said}");
    }
    let (read, _) = ns(&f, "agents", &[]);
    for (role, rest, why) in [
        (
            "coordinator",
            ["--host", "echoer"],
            "echoer is an agent of your own",
        ),
        (
            "builder",
            ["--host", "echo"],
            "there is no agent named echo; agents: antigravity, claude, codex, cursor, echoer",
        ),
        ("builder", ["--model", "opus"], "takes no model or effort"),
    ] {
        let (said, code) = set(role, rest);
        assert_eq!(code, 2, "{said}");
        assert!(said.contains(why), "{said}");
    }
    let value = "{\"host\": \"echoer\", \"model\": \"opus\"}";
    let whole = ["agents.builder", value, "--scope", "project"];
    let (said, code) = ns(&f, "set-rule", &whole);
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("takes no model or effort"), "{said}");
    assert_eq!(ns(&f, "agents", &[]).0, read);
    let (said, code) = ns(&f, "start-shift", &["--plan", "later", "--host", "echoer"]);
    assert_eq!(code, 2, "{said}");
    assert!(said.contains("echoer is an agent of your own"), "{said}");
}

#[test]
fn a_word_at_fault_in_a_plans_agents_is_named_and_nothing_is_written() {
    let f = Fixture::new("agents-misnamed");
    site(&f);
    Person::of(&f);
    let run = |verb: &str, rest: &[&str]| ns(&f, verb, rest);
    let file = f.project.join(".nightshift/plans/later/punch-list.md");
    let held = crate::support::read_record(&file).expect("the plan");
    for rest in [
        &["--plan", "later", "--coordinator", "claude as Ada"][..],
        &["--plan", "later", "--builder", "vim"],
        &["--plan", "later", "--builder", "codex with personal/xls"],
        &["--plan", "later", "--builders", "2 × claude modle opus"],
    ] {
        let (said, code) = run("agents", rest);
        assert_eq!(code, 2, "{said}");
    }
    assert!(run("agents", &["--plan", "later", "--builder", "vim"])
        .0
        .contains("there is no agent named vim; agents: antigravity, claude, codex, cursor"));
    let zed = ["--plan", "later", "--builder", "codex as \"Zed\" (z9z9)"];
    let (said, code) = run("agents", &zed);
    assert!(
        code == 2 && said.contains("there is no character named z9z9; characters: "),
        "{said}"
    );
    assert!(said.contains("k3x9 (Ada)"), "{said}");
    assert_eq!(crate::support::read_record(&file).expect("the plan"), held);
}

#[test]
fn a_plans_agents_characters_and_competition_are_set_read_back_and_cleared() {
    let f = Fixture::new("agents-characters");
    site(&f);
    Person::of(&f);
    let run = |verb: &str, rest: &[&str]| ns(&f, verb, rest);
    let file = f.project.join(".nightshift/plans/later/punch-list.md");
    let before = crate::support::read_record(&file).expect("the plan");
    let ada = "claude model opus as \"Ada\" (k3x9) without personal/pdf";
    let same = "cursor as \"Ada\" (k3x9) with personal/pdf";
    let (said, code) = run(
        "agents",
        &[
            "--plan",
            "later",
            "--coordinator",
            ada,
            "--builders",
            "at most 2 at once: 1 × codex as no character",
            "--review",
            same,
        ],
    );
    assert_eq!(code, 0, "{said}");
    let (read, _) = run("agents", &["--plan", "later"]);
    assert_eq!(read, format!("coordinator {ada}\nbuilders at most 2 at once: 1 × codex as no character\nbuilder \nreview {same}\nfallback \n"));
    let (said, code) = run(
        "competition",
        &[
            "set",
            "--plan",
            "later",
            "--item",
            "aa11",
            "--candidates",
            "3, one after the other",
            "--candidate",
            &format!("2={ada}"),
            "--judge",
            &format!("{same}; codex"),
            "--judging",
            "majority",
        ],
    );
    assert_eq!(code, 0, "{said}");
    let (read, _) = run(
        "competition",
        &["show", "--plan", "later", "--item", "aa11"],
    );
    assert_eq!(read, format!("plan 3 candidates, one after the other, judge {same}; codex\njudging majority vote\ncandidate 2 by {ada}\n"));
    run(
        "competition",
        &[
            "set",
            "--plan",
            "later",
            "--item",
            "aa11",
            "--candidates",
            "none",
        ],
    );
    let (said, code) = run(
        "agents",
        &[
            "--plan",
            "later",
            "--coordinator",
            "",
            "--builders",
            "",
            "--review",
            "",
        ],
    );
    assert_eq!(code, 0, "{said}");
    assert_eq!(
        crate::support::read_record(&file)
            .expect("the plan")
            .replace("\n\n\n", "\n\n"),
        before
    );
}

/// A helper added to one plan is accepted in that plan's Builders line, and Nightshift starts it.
/// A helper added to the shift itself is started the same way.
#[test]
fn a_helper_of_one_plan_or_shift_is_accepted_and_started() {
    let f = crate::competition::shift(
        "agents-plan-helper",
        "- [ ] **1. One.** <!-- id: aa11 -->\n",
    );
    f.file(
        "plans/later/punch-list.md",
        "# Punch List — Later\n\n## Shift\n\n- Main: claude\n- Builders: at most 1 at once: 1 × grok\n\n## Items\n\n- [ ] **1. Three.** <!-- id: cc33 -->\n",
    );
    let helper = f.project.join("grok.sh");
    crate::support::write_record(&helper, "echo started > \"$2/grok-ran\"\n").expect("the helper");
    let command = format!(
        "{{\"grok\": {{\"command\": \"sh {} {{prompt}} {{workdir}}\"}}}}",
        crate::support::json_path(&helper)
    );
    let (said, code) = ns(
        &f,
        "set-rule",
        &[
            "agents.custom",
            &command,
            "--scope",
            "plan",
            "--plan",
            "later",
        ],
    );
    assert_eq!(code, 0, "{said}");
    let (said, code) = ns(
        &f,
        "agents",
        &[
            "--plan",
            "later",
            "--builders",
            "at most 1 at once: 1 × grok",
        ],
    );
    assert_eq!(code, 0, "{said}");
    assert!(said.contains("grok"), "{said}");
    let (out, err, code) = crate::competition::ns_with(
        &f,
        &["start-shift", "--plan", "later", "--host", "claude"],
        &[],
    );
    let said = format!("{out}{err}");
    assert_eq!(code, 0, "{said}");
    // Start without a background worker places the shift; the conversation arms it.
    f.file("shifts/later/runtime/.shift-armed", "");
    let (said, _, code) = crate::competition::ns_with(
        &f,
        &["start-agent", "--item", "cc33", "--custom", "grok"],
        &[("NIGHTSHIFT_SHIFT", "later".to_owned())],
    );
    assert_eq!(code, 0, "{said}");
    crate::reading::ended(
        &f.project
            .join(".nightshift/shifts/later/agents/builder-cc33/runtime"),
    );

    crate::support::shift_rule(
        &f,
        "night",
        &["agents", "custom", "late"],
        serde_json::json!({ "command": format!("sh {} {{prompt}} {{workdir}}", crate::support::json_path(&helper)) }),
    );
    let (said, _, code) = crate::competition::ns_with(
        &f,
        &["start-agent", "--item", "aa11", "--custom", "late"],
        &[],
    );
    assert_eq!(code, 0, "{said}");
}
