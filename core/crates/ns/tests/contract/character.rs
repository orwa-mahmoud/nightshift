//! The character and the skills an agent of a shift works with, on real starts of a stand-in
//! `claude` and of custom agents: what each is told, what it can read, and that the shift goes on
//! with what it took when the person's own change under it.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use nightshift_infra::app_store::AppStore;
use serde_json::json;

use crate::agents_gone::stand_in;
use crate::competition::{ns_with, shift};
use crate::support::Fixture;

/// Ada has `pdf` switched on and `charts` off; Bo has no skill. `lib` is a library of one skill.
const LIST: &str = r#"# Punch List — night

## Shift

- Main: claude as "Mo" (m0m0)
- Builders: at most 3 at once: 2 × quick as "Bo" (b2b2)

## Items

- [ ] **1. One.** <!-- id: aa11 -->
  - Builder: claude model opus as "Ada" (k3x9)
  - Review: claude as "Ada" (k3x9) with personal/charts without personal/pdf
  - Fallback: quick as "Bo" (b2b2)
- [ ] **2. Two.** <!-- id: bb22 -->
  - Builder: quick as "Zed" (z9z9)
- [ ] **3. Three.** <!-- id: cc33 -->
"#;

/// A `claude` that keeps the prompt it was given and what the process list shows while it works,
/// then runs the script its test wrote.
const CLAUDE: &str = r#"[ "$1" = --version ] && exit 0
printf '%s\n' "$@" > "$HOME/args.$NIGHTSHIFT_SHIFT"
cat > "$HOME/told.$NIGHTSHIFT_SHIFT"
ps -A -ww -o args= | grep -F "$CLAUDE_PROJECT_DIR" > "$HOME/shown.$NIGHTSHIFT_SHIFT"
[ -f "$HOME/asks" ] && . "$HOME/asks" > "$HOME/said.$NIGHTSHIFT_SHIFT" 2>&1
echo work >> made.txt
sleep 3
"#;

fn skill(folder: &Path, key: &str, body: &str) {
    fs::create_dir_all(folder.join("refs")).expect("a folder");
    fs::write(
        folder.join("SKILL.md"),
        format!("---\nname: {key}\ndescription: What {key} is for.\n---\n{body}\n"),
    )
    .expect("a skill");
    fs::write(folder.join("refs/more.md"), format!("more of {key}\n")).expect("a file of it");
}

struct Person {
    app: PathBuf,
}

impl Person {
    fn of(f: &Fixture) -> Self {
        let app = f.project.join(".home/.config/nightshift/app");
        fs::create_dir_all(&app).expect("the app folder");
        let person = Self { app };
        person.character("m0m0", "Mo", "Mo keeps the plan in view.", &json!([]));
        person.character(
            "k3x9",
            "Ada",
            "Ada doubts every number.",
            &json!([
                { "source": "personal", "key": "pdf", "enabled": true },
                { "source": "personal", "key": "charts", "enabled": false },
            ]),
        );
        person.character("b2b2", "Bo", "Bo writes short sentences.", &json!([]));
        skill(&person.app.join("skills/pdf"), "pdf", "PDF BODY");
        skill(&person.app.join("skills/charts"), "charts", "CHARTS BODY");
        person
    }

    fn character(&self, id: &str, name: &str, words: &str, skills: &serde_json::Value) {
        let record = json!({
            "id": id, "createdAt": "2026-12-13T08:00:00.000Z", "name": name,
            "instructions": words, "skills": skills,
            "preferredSeats": [{ "host": "codex", "model": "codex-only" }],
        });
        AppStore::open(&self.app)
            .and_then(|s| s.put_character(id, &record.to_string()))
            .expect("the character is kept");
    }
}

/// The shift `night` with `LIST`, its person's characters, and a stand-in `claude`.
fn night(name: &str) -> (Fixture, Person) {
    let f = shift(name, "- [ ] **1. One.** <!-- id: aa11 -->\n");
    let person = Person::of(&f);
    let bin = f.project.join(".home/bin");
    fs::create_dir_all(&bin).expect("a folder");
    stand_in(&f, &bin.join("claude"), CLAUDE);
    f.file("shifts/night/punch-list.md", LIST);
    (f, person)
}

fn ns(f: &Fixture, args: &[&str]) -> (String, i32) {
    let bin = f.project.join(".home/bin");
    let path = std::env::var("PATH").unwrap_or_default();
    let env = [
        ("PATH", format!("{}:{path}", bin.display())),
        ("NS_BIN", env!("CARGO_BIN_EXE_ns").to_owned()),
        ("NIGHTSHIFT_WORKER_SETTLE_SECONDS", "1".to_owned()),
    ];
    let (out, err, code) = ns_with(f, args, &env);
    (format!("{out}{err}"), code)
}

fn snapshot(f: &Fixture) -> String {
    let args = ["start-preflight", "--host", "claude", "--phase", "snapshot"];
    let (said, code) = ns(f, &args);
    assert_eq!(code, 0, "{said}");
    said
}

fn home(f: &Fixture, file: &str) -> String {
    fs::read_to_string(f.project.join(".home").join(file)).unwrap_or_default()
}

/// What the agent whose folder is `agent` keeps as `file`, once it has ended.
fn ended(f: &Fixture, agent: &str, file: &str) -> String {
    let runtime = f
        .project
        .join(".nightshift/shifts/night/agents")
        .join(agent)
        .join("runtime");
    let deadline = Instant::now() + Duration::from_secs(40);
    while !fs::read_to_string(runtime.join("worker-result")).is_ok_and(|t| t.contains("exit=")) {
        assert!(Instant::now() < deadline, "{agent} never ended");
        std::thread::sleep(Duration::from_millis(100));
    }
    fs::read_to_string(runtime.join(file)).unwrap_or_default()
}

fn start(f: &Fixture, rest: &[&str]) -> String {
    let mut args = vec!["start-agent", "--item", "aa11"];
    args.extend(rest);
    let (said, code) = ns(f, &args);
    assert_eq!(code, 0, "{said}");
    said
}

/// A custom agent, whose command line is all it is given, was told how to read who it acts as and
/// none of it, and reads it.
fn reads_itself(f: &Fixture, agent: &str, told: &str) {
    assert!(!told.contains("Bo writes short sentences."), "{told}");
    assert!(
        told.contains(&format!("character --shift {agent}")),
        "{told}"
    );
    let (said, code) = ns(f, &["character", "--shift", agent]);
    assert!(
        code == 0 && said.contains("Bo writes short sentences."),
        "{said}"
    );
}

fn asks(f: &Fixture, script: &str) {
    fs::write(f.project.join(".home/asks"), script).expect("what it asks");
}

#[test]
fn an_agent_is_told_its_own_character_and_reads_a_skill_only_when_it_asks() {
    let (f, _) = night("character-given");
    snapshot(&f);
    asks(
        &f,
        r#"read_skill() { "$NS_BIN" character --project "$CLAUDE_PROJECT_DIR" skill "$@"; echo "= $?"; }
read_skill personal/pdf
read_skill personal/pdf refs/more.md
read_skill personal/charts
read_skill personal/pdf ../skill.json
read_skill personal/pdf /etc/hosts
read_skill personal/pdf --shift night
NIGHTSHIFT_SHIFT=night "$NS_BIN" character --project "$CLAUDE_PROJECT_DIR"; echo "= $?"
"#,
    );
    // No host named: the item's own line says it.
    start(&f, &[]);
    let record = ended(&f, "builder-aa11", "agent");
    let told = home(&f, "told.night-builder-aa11");
    assert!(told.contains("act as Ada") && told.contains("Ada doubts every number."));
    assert!(told.contains("- personal/pdf: What pdf is for."), "{told}");
    for hidden in ["PDF BODY", "charts", "Bo writes", "Mo keeps"] {
        assert!(!told.contains(hidden), "{hidden}: {told}");
    }
    let args = home(&f, "args.night-builder-aa11");
    assert!(args.contains("--model\nopus"), "{args}");
    let shown = home(&f, "shown.night-builder-aa11");
    assert!(
        shown.contains("--session-id") && !shown.contains("doubts every number"),
        "{shown}"
    );

    let said = home(&f, "said.night-builder-aa11");
    let answers: Vec<&str> = said.split("= ").collect();
    assert!(answers[0].contains("PDF BODY") && answers[0].contains("- refs/more.md"));
    assert!(answers[1].starts_with("0\n") && answers[1].contains("more of pdf"));
    for (n, why) in [
        (2, "personal/charts is not a skill of this assignment"),
        (3, "is not inside the skill"),
        (4, "is not inside the skill"),
        (5, "not the Coordinator of the shift night"),
        (6, "not the Coordinator of the shift night"),
    ] {
        assert!(answers[n].contains(why), "{n}: {said}");
        assert!(answers[n + 1].starts_with('1'), "{n}: {said}");
    }
    assert!(!said.contains("CHARTS BODY"), "{said}");

    // Its history names the character and the skills, and nothing private.
    let acts = r#"as "Ada" (k3x9) with personal/pdf"#;
    assert!(record.contains(&format!("acts={acts}\n")), "{record}");
    let log = fs::read_to_string(
        f.project
            .join(".nightshift/shifts/night/runtime/shift-log.md"),
    )
    .expect("the log");
    assert!(
        log.contains(&format!("· claude model opus {acts}")),
        "{log}"
    );
    assert!(!format!("{record}{log}").contains("doubts"));
    let seats = nightshift_application::app::timeline::counted(&f.project, "night")
        .expect("the timeline reads")
        .seats;
    let seat = seats.iter().find(|s| s.item_id == "aa11").expect("a seat");
    assert_eq!(
        seat.character.as_ref().map(|c| c.name.as_str()),
        Some("Ada")
    );

    // The Coordinator's conversation reads its own, and no launched agent's while that one works.
    let (said, code) = ns(&f, &["character"]);
    assert!(
        code == 0 && said.contains("Mo keeps the plan in view."),
        "{said}"
    );
}

#[test]
fn a_shift_goes_on_with_what_it_took_through_an_edit_a_lost_source_a_resume_and_a_fallback() {
    let (f, person) = night("character-kept");
    let said = snapshot(&f);
    assert!(
        said.contains(r#"ok character the Coordinator works as "Mo" (m0m0): run "#),
        "{said}"
    );
    person.character("k3x9", "Ada", "Ada guesses.", &json!([]));
    fs::remove_dir_all(person.app.join("skills/pdf")).expect("the source goes");
    asks(
        &f,
        "\"$NS_BIN\" character --project \"$CLAUDE_PROJECT_DIR\" skill personal/pdf\n",
    );
    for verb in ["started", "resumed"] {
        let said = start(&f, &["--host", "claude"]);
        assert!(
            said.contains("Ada was changed since the shift began"),
            "{said}"
        );
        assert!(said.contains("personal/pdf no longer offers it"), "{said}");
        ended(&f, "builder-aa11", "agent");
        let told = home(&f, "told.night-builder-aa11");
        assert!(told.contains("Ada doubts every number."), "{verb}: {told}");
        assert!(
            home(&f, "said.night-builder-aa11").contains("PDF BODY"),
            "{verb}"
        );
    }
    let log = || {
        fs::read_to_string(
            f.project
                .join(".nightshift/shifts/night/runtime/shift-log.md"),
        )
        .expect("the log")
    };
    assert_eq!(
        log().matches("Ada was changed since").count(),
        1,
        "said once"
    );

    // The fallback takes the same item over as its own line says, on an agent of the owner's.
    start(&f, &["--custom", "quick"]);
    let told = ended(&f, "builder-aa11", "worker-output.log");
    reads_itself(&f, "night-builder-aa11", &told);
    assert!(
        !told.contains("Ada") && !told.contains("personal/pdf"),
        "{told}"
    );
    assert!(log().contains(r#"· quick as "Bo" (b2b2)"#), "{}", log());

    // Opposite switches for the same character, as its Reviewer, whose role stands.
    start(&f, &["--review"]);
    ended(&f, "review-aa11", "agent");
    let told = home(&f, "told.night-review-aa11");
    assert!(
        told.contains("- personal/charts:") && !told.contains("- personal/pdf:"),
        "{told}"
    );
    assert!(
        told.contains("what you may change stay as they are"),
        "{told}"
    );
}

#[test]
fn a_character_that_is_not_there_stops_its_own_agent_and_is_never_replaced() {
    let (f, _) = night("character-missing");
    let (said, code) = ns(&f, &["character", "list"]);
    assert_eq!(code, 0, "{said}");
    assert!(
        said.contains("Builder of item bb22: quick\n  problem: there is no character Zed (z9z9)"),
        "{said}"
    );
    assert!(said.contains(r#"Reviewer of item aa11: claude as "Ada" (k3x9) with personal/charts"#));
    assert!(!said.contains("doubts"), "{said}");
    snapshot(&f);
    let (said, code) = ns(&f, &["start-agent", "--item", "bb22"]);
    assert_eq!(code, 1, "{said}");
    assert!(
        said.contains("refuse character there is no character Zed"),
        "{said}"
    );
    assert!(!f
        .project
        .join(".nightshift/shifts/night/agents/builder-bb22")
        .exists());

    // The Coordinator's own stops the start.
    f.file("shifts/night/punch-list.md", &LIST.replace("m0m0", "n0n0"));
    let (said, code) = ns(&f, &["start-preflight", "--host", "claude"]);
    assert_eq!(code, 1, "{said}");
    assert!(
        said.contains("refuse character Coordinator: there is no character Mo (n0n0)"),
        "{said}"
    );
}

#[test]
fn a_builder_of_the_shift_and_a_subagent_work_as_their_lines_say() {
    let (f, _) = night("character-pool");
    let (said, code) = ns(&f, &["start-agent", "--item", "cc33"]);
    assert_eq!(code, 0, "{said}");
    assert!(
        said.contains("ok private quick takes its prompt on its command line"),
        "{said}"
    );
    let told = ended(&f, "builder-cc33", "worker-output.log");
    reads_itself(&f, "night-builder-cc33", &told);

    let said = start(&f, &["--host", "claude", "--subagent", "a1b2c3"]);
    assert!(said.contains("have the subagent run `"), "{said}");
    let (said, code) = ns(&f, &["character", "--shift", "night-builder-aa11"]);
    assert_eq!(code, 0, "{said}");
    assert!(
        said.starts_with("You are the Builder of item aa11 in the shift night.")
            && said.contains("Ada doubts every number."),
        "{said}"
    );
    let skill = ["character", "skill", "--shift", "night-builder-aa11"];
    let (said, code) = ns(&f, &[&skill[..], &["personal/pdf"]].concat());
    assert!(code == 0 && said.contains("PDF BODY"), "{said}");
    let (said, code) = ns(&f, &[&skill[..], &["personal/charts"]].concat());
    assert!(code == 1 && !said.contains("CHARTS BODY"), "{said}");
}

#[test]
fn another_host_never_gets_the_model_of_the_first() {
    let (f, _) = night("character-other-host");
    let rules = f.project.join(".nightshift/rules.json");
    let text = fs::read_to_string(&rules).expect("the rules").replacen(
        "\"agents\": {",
        "\"agents\": {\"builder\": {\"host\": \"codex\", \"model\": \"codex-default\", \"effort\": \"high\", \"fallback\": []}, ",
        1,
    );
    fs::write(&rules, text).expect("the rules");
    let (said, code) = ns(&f, &["start-agent", "--item", "cc33", "--host", "claude"]);
    assert_eq!(code, 0, "{said}");
    ended(&f, "builder-cc33", "agent");
    let args = home(&f, "args.night-builder-cc33");
    assert!(
        !args.contains("--model") && !args.contains("--effort"),
        "{args}"
    );
    // Neither the project's, nor the model a character prefers on another agent.
    f.file(
        "shifts/night/punch-list.md",
        &LIST.replace("claude model opus as", "as"),
    );
    start(&f, &["--host", "claude"]);
    ended(&f, "builder-aa11", "agent");
    let args = home(&f, "args.night-builder-aa11");
    assert!(
        home(&f, "told.night-builder-aa11").contains("act as Ada") && !args.contains("--model"),
        "{args}"
    );
}

#[test]
fn a_coordinator_in_the_background_is_told_who_it_acts_as() {
    let (f, _) = night("character-background");
    f.file(
        "plans/later/punch-list.md",
        &LIST
            .replace("# Punch List — night", "# Punch List — Later")
            .replace("claude as \"Mo\"", "as \"Mo\""),
    );
    // The line names no agent, and neither does the project: the character's own seat is Codex.
    let args = [
        "start-shift",
        "--plan",
        "later",
        "--host",
        "claude",
        "--background",
    ];
    let (said, code) = ns(&f, &args);
    assert_eq!(code, 0, "{said}");
    let told = home(&f, "told.later");
    assert!(
        told.contains("act as Mo") && told.contains("Mo keeps the plan in view."),
        "{told}"
    );
    assert!(!home(&f, "args.later").contains("codex-only"));
    let shown = home(&f, "shown.later");
    assert!(
        shown.contains("--session-id") && !shown.contains("keeps the plan in view"),
        "{shown}"
    );
    let (said, code) = ns(&f, &["stop-shift", "--shift", "later", "--reason", "done"]);
    assert_ne!(code, 2, "{said}");
}

#[test]
fn a_revived_coordinator_is_reminded_and_one_started_fresh_is_told_again() {
    let (f, person) = night("character-revived");
    snapshot(&f);
    person.character("m0m0", "Mo", "Mo forgot.", &json!([]));
    f.file("shifts/night/runtime/.shift-session", "s1\n\n\n\nclaude\n");
    fs::write(
        f.project.join(".home/bin/claude"),
        "#!/bin/sh\n[ \"$1\" = agents ] && { echo '[]'; exit 0; }\nprintf '%s\\n' \"$@\" >> \"$HOME/launched\"\nprintf '%s\\n===\\n' \"$(cat)\" >> \"$HOME/orders\"\nexit 1\n",
    )
    .expect("a claude that fails");
    let path = std::env::var("PATH").unwrap_or_default();
    let config = f.project.join(".home/.claude").display().to_string();
    let (out, err, code) = ns_with(
        &f,
        &[
            "watchman",
            "--host",
            "claude",
            "--interval",
            "20",
            "--max-wakes",
            "1",
        ],
        &[
            (
                "PATH",
                format!("{}:{path}", f.project.join(".home/bin").display()),
            ),
            ("NIGHTSHIFT_WATCH_SLEEP", "0".to_owned()),
            ("NIGHTSHIFT_WATCH_RETRY", "0 0".to_owned()),
            ("CLAUDE_CONFIG_DIR", config),
        ],
    );
    let orders = home(&f, "orders");
    let orders: Vec<&str> = orders.split("===\n").filter(|o| !o.is_empty()).collect();
    let [resumed, .., fresh] = orders.as_slice() else {
        panic!("{code} {orders:?} {out}{err}");
    };
    assert!(
        resumed.contains("You work as Mo in this shift: `"),
        "{resumed}"
    );
    assert!(!resumed.contains("keeps the plan in view"), "{resumed}");
    assert!(fresh.contains("Mo keeps the plan in view."), "{fresh}");
    assert!(!fresh.contains("Mo forgot."), "{fresh}");
}
