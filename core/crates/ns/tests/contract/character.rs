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

pub struct Person {
    app: PathBuf,
}

impl Person {
    fn of(f: &Fixture) -> Self {
        Self::at(&f.project.join(".home"))
    }

    /// The person whose home is `home`, with the characters Mo, Ada and Bo.
    pub fn at(home: &Path) -> Self {
        let app = home.join(".config/nightshift/app");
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
fn an_agent_nobody_names_runs_on_what_the_coordinator_runs_on() {
    let (f, _) = night("character-coordinators-own");
    f.file(
        "plans/later/punch-list.md",
        "# Punch List — Later\n\n## Shift\n\n- Main: claude model opus effort high\n\n## Items\n\n- [ ] **1. One.** <!-- id: aa11 -->\n  - Candidates: 2\n    - codex\n  - Judging: by coin toss\n",
    );
    let (said, code) = ns(&f, &["start-shift", "--plan", "later", "--background"]);
    assert_eq!(code, 0, "{said}");
    // What cannot work as the plan says it is told with the start.
    assert!(said.contains("by coin toss"), "{said}");
    assert!(
        said.contains("warn plan Builder 1 of item aa11: "),
        "{said}"
    );
    let (said, _) = ns(&f, &["character", "list", "--shift", "later"]);
    assert!(
        said.contains("Builder 2 of item aa11: claude model opus effort high\n"),
        "{said}"
    );
    ns(
        &f,
        &["competition", "start", "--shift", "later", "--item", "aa11"],
    );
    let args = home(&f, "args.later-builder2-aa11");
    assert!(args.contains("opus") && args.contains("high"), "{args}");
    ns(&f, &["stop-shift", "--shift", "later", "--reason", "done"]);
}

#[test]
fn a_background_start_on_an_agent_that_is_not_there_leaves_the_plan_where_it_waits() {
    let (f, _) = night("character-no-agent");
    let plan = LIST.replace("# Punch List — night", "# Punch List — Later");
    f.file("plans/later/punch-list.md", &plan);
    let bin = f.project.join(".home/empty-bin");
    fs::create_dir_all(&bin).expect("a folder");
    let env = [("PATH", crate::support::system_path(&bin))];
    let args = [
        "start-shift",
        "--plan",
        "later",
        "--host",
        "codex",
        "--background",
    ];
    let (out, err, code) = ns_with(&f, &args, &env);
    assert_eq!(code, 1, "{out}{err}");
    assert!(out.contains("not installed"), "{out}{err}");
    assert!(f
        .project
        .join(".nightshift/plans/later/punch-list.md")
        .is_file());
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
    // The list it reads lies in the owner's folder, so its own copy is named before the list.
    let record = fs::read_to_string(
        f.project
            .join(".nightshift/shifts/later/runtime/shift-worktree"),
    )
    .expect("the shift's worktree");
    let own = record
        .lines()
        .find_map(|l| l.strip_prefix("path="))
        .expect("where it is");
    let names = |what: &str| told.find(what).expect("named in what it is told");
    assert!(names(own) < names("punch-list.md"), "{told}");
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
    let launched = home(&f, "launched");
    assert!(
        launched.contains("--resume\ns1") && !launched.contains("keeps the plan in view"),
        "{launched}"
    );
}

/// The punch list `LIST`, with `pool` as its Builders line.
fn with_builders(f: &Fixture, pool: &str) {
    f.file(
        "shifts/night/punch-list.md",
        &LIST.replace(
            "at most 3 at once: 2 × quick as \"Bo\" (b2b2)",
            &format!("at most 9 at once: {pool}"),
        ),
    );
}

/// Starts the Builder of item cc33 with `more` and waits for it to end: what was said, the exit
/// code and the record of what it was started as.
fn go(f: &Fixture, more: &[&str]) -> (String, i32, String) {
    let (said, code) = ns(f, &[&["start-agent", "--item", "cc33"], more].concat());
    (said, code, ended(f, "builder-cc33", "agent"))
}

/// A shift whose second line of Builders, which names no character, has built item cc33 once; and
/// the record of what that Builder was started as.
fn built_once(name: &str) -> (Fixture, String) {
    let (f, _) = night(name);
    with_builders(&f, r#"1 × claude as "Ada" (k3x9); 2 × claude model opus"#);
    let (said, code, first) = go(&f, &["--host", "claude", "--model", "opus"]);
    assert_eq!(code, 0, "{said}");
    assert!(
        first.contains("host=claude\n") && first.contains("model=opus\n"),
        "{first}"
    );
    assert!(!first.contains("acts="), "{first}");
    (f, first)
}

#[test]
fn an_agent_started_again_stays_what_it_was_started_as() {
    let (f, first) = built_once("character-stays");
    for more in [
        &[][..],
        &["--host", "claude"],
        &["--follow-up", "Say more."],
    ] {
        let (said, code, record) = go(&f, more);
        assert_eq!(code, 0, "{more:?}: {said}");
        let given = |record: &str| {
            let is_given = |l: &&str| !l.starts_with("starter");
            record
                .lines()
                .filter(is_given)
                .map(str::to_owned)
                .collect::<Vec<_>>()
        };
        assert_eq!(given(&record), given(&first), "{more:?}");
        assert!(!home(&f, "told.night-builder-cc33").contains("act as"));
        assert!(home(&f, "args.night-builder-cc33").contains("--model\nopus"));
    }
}

#[test]
fn a_refused_start_changes_nothing_whatever_it_named() {
    let (f, _) = built_once("character-refused");
    let runtime = f
        .project
        .join(".nightshift/shifts/night/agents/builder-cc33/runtime");
    let records = || {
        ["agent", ".ended", "follow-ups.md", "worker-result"]
            .map(|name| fs::read_to_string(runtime.join(name)).ok())
    };
    let before = records();
    let (said, code, _) = go(&f, &["--host", "codex", "--follow-up", "Never asked."]);
    assert_eq!(code, 1, "{said}");
    assert_eq!(records(), before, "{said}");
    // So does one whose CLI is there and leaves at once.
    let cli = f.project.join(".home/bin/claude");
    fs::write(&cli, "#!/bin/sh\necho 'no such model' >&2\nexit 1\n").expect("a broken one");
    let (said, code, _) = go(&f, &["--model", "sonnet", "--follow-up", "Never asked."]);
    assert_eq!(code, 1, "{said}");
    assert_eq!(records()[..3], before[..3], "{said}");
}

#[test]
fn words_change_one_part_of_an_agent_and_the_rest_stays() {
    let (f, _) = built_once("character-words");
    // The Coordinator changes one part in words, and the rest stays.
    let (said, code, record) = go(&f, &["--model", "sonnet"]);
    assert_eq!(code, 0, "{said}");
    assert!(
        record.contains("model=sonnet\n") && !record.contains("acts="),
        "{record}"
    );
    // The owner changes the line it worked by.
    with_builders(&f, r#"1 × claude as "Ada" (k3x9); 2 × claude model haiku"#);
    let (said, code, record) = go(&f, &[]);
    assert_eq!(code, 0, "{said}");
    assert!(record.contains(r#"acts=as "Ada" (k3x9)"#), "{record}");
}

#[test]
fn a_fallback_that_took_an_item_over_goes_on_with_it() {
    let (f, _) = night("character-fallback-stays");
    start(&f, &["--host", "claude"]);
    ended(&f, "builder-aa11", "agent");
    start(&f, &["--custom", "quick"]);
    ended(&f, "builder-aa11", "agent");
    start(&f, &[]);
    let record = ended(&f, "builder-aa11", "agent");
    assert!(
        record.contains("host=quick\n") && record.contains(r#"acts=as "Bo" (b2b2)"#),
        "{record}"
    );
}

#[cfg(unix)]
#[test]
fn a_skill_that_cannot_be_read_is_told_before_the_start_and_mending_it_is_enough() {
    let (f, person) = night("character-unreadable");
    let file = person.app.join("skills/pdf/SKILL.md");
    let outside = f.project.join(".home/pdf.md");
    fs::rename(&file, &outside).expect("moved out");
    std::os::unix::fs::symlink(&outside, &file).expect("linked");
    let why = "the skill personal/pdf cannot be read: ";
    let (said, _) = ns(&f, &["character", "list"]);
    assert!(said.contains(&format!("  problem: {why}")), "{said}");
    let (said, _) = ns(&f, &["start-preflight", "--host", "claude"]);
    assert!(
        said.contains(&format!("warn character Builder of item aa11: {why}")),
        "{said}"
    );
    f.file("shifts/night/runtime/.shift-armed", "");
    let (said, code) = ns(&f, &["start-agent", "--item", "aa11"]);
    assert!(
        code == 1 && said.contains(&format!("refuse character {why}")),
        "{said}"
    );
    let kept = f
        .project
        .join(".nightshift/shifts/night/runtime/characters");
    assert!(!kept.join("skills").exists(), "nothing of it is kept");

    fs::remove_file(&file).expect("the link goes");
    fs::rename(&outside, &file).expect("mended");
    asks(
        &f,
        "\"$NS_BIN\" character --project \"$CLAUDE_PROJECT_DIR\" skill personal/pdf\n",
    );
    start(&f, &[]);
    ended(&f, "builder-aa11", "agent");
    assert!(home(&f, "said.night-builder-aa11").contains("PDF BODY"));

    // A copy the shift cannot read is taken anew.
    let copies = fs::read_dir(kept.join("skills")).expect("the copies");
    for copy in copies.map(|c| c.expect("a copy").path()) {
        fs::remove_file(copy.join("package/SKILL.md")).expect("it breaks");
    }
    start(&f, &[]);
    ended(&f, "builder-aa11", "agent");
    assert!(home(&f, "said.night-builder-aa11").contains("PDF BODY"));
}

#[test]
fn instructions_a_host_cannot_be_given_are_refused_before_a_launch_with_the_reason() {
    let (f, person) = night("character-too-long");
    let long = "word ".repeat(2_200_000);
    for (words, why) in [
        (
            long.as_str(),
            "is 11000000 characters long, and claude takes at most",
        ),
        ("Ada\u{0}doubts", "holds a NUL character"),
    ] {
        person.character("k3x9", "Ada", words, &json!([]));
        let (said, _) = ns(&f, &["character", "list"]);
        assert!(said.contains(why), "{said}");
        let (said, code) = ns(&f, &["start-agent", "--item", "aa11"]);
        assert!(
            code == 1 && said.contains("the text of Ada's instructions") && said.contains(why),
            "{said}"
        );
        assert!(!f
            .project
            .join(".nightshift/shifts/night/agents/builder-aa11")
            .exists());
    }
    // A long text that the host takes gets there whole.
    person.character("k3x9", "Ada", &"word ".repeat(600_000), &json!([]));
    start(&f, &[]);
    ended(&f, "builder-aa11", "agent");
    assert!(home(&f, "told.night-builder-aa11").len() > 2_900_000);
}

#[test]
fn a_launch_that_fails_leaves_its_error_in_the_log() {
    let (f, _) = night("character-launch-fails");
    start(&f, &[]);
    ended(&f, "builder-aa11", "agent");
    let runtime = f
        .project
        .join(".nightshift/shifts/night/agents/builder-aa11/runtime");
    let output = runtime.join("worker-output.log");
    fs::remove_file(&output).expect("the output goes");
    fs::create_dir(&output).expect("a folder where the output belongs");
    let records = || ["agent", "worker-result"].map(|n| fs::read_to_string(runtime.join(n)).ok());
    let before = records();
    let (said, code) = ns(&f, &["start-agent", "--item", "aa11"]);
    assert_eq!(code, 1, "{said}");
    assert_eq!(records(), before, "{said}");
    let left = fs::read_dir(&runtime).expect("the runtime folder");
    assert!(
        !left
            .filter_map(Result::ok)
            .any(|e| e.file_name().to_string_lossy().starts_with("worker-prompt")),
        "its prompt is taken away"
    );
    let log = fs::read_to_string(
        f.project
            .join(".nightshift/shifts/night/runtime/shift-log.md"),
    )
    .expect("the log");
    let why = std::io::Error::from(std::io::ErrorKind::IsADirectory).to_string();
    let told = |text: &str| {
        let line = text
            .lines()
            .find(|l| l.contains("could not be started headless: "));
        line.is_some_and(|l| l.to_lowercase().contains(&why))
    };
    assert!(told(&said) && told(&log), "{said}\n{log}");
}

#[test]
fn a_character_made_from_the_command_line_is_one_a_line_can_name() {
    let (f, _) = night("character-made");
    let words = "Kim reads the whole diff first.";
    let (said, code) = ns(&f, &["character", "new", "--name", "Kim", "--text", words]);
    assert_eq!(code, 0, "{said}");
    let line = said.trim().strip_prefix("ok new ").expect("its words");
    let (all, _) = ns(&f, &["character", "all"]);
    assert!(all.contains(&format!("character\t{line}\n")), "{all}");
    assert!(
        all.contains("skill\tpersonal/pdf\tWhat pdf is for.\n"),
        "{all}"
    );
    f.file(
        "shifts/night/punch-list.md",
        &LIST.replace(r#"as "Mo" (m0m0)"#, line),
    );
    let (agents, _) = ns(&f, &["character", "list"]);
    assert!(agents.contains(&format!("claude {line}\n")), "{agents}");
    snapshot(&f);
    let (told, code) = ns(&f, &["character"]);
    assert!(code == 0 && told.contains(words), "{told}");
}

/// `ns character` with `args`, which did what they say.
fn done(f: &Fixture, args: &[&str]) -> String {
    let mut all = vec!["character"];
    all.extend(args);
    let (said, code) = ns(f, &all);
    assert_eq!(code, 0, "{said}");
    said
}

#[test]
fn a_change_from_the_command_line_sets_what_it_names_and_a_refused_one_sets_nothing() {
    let (f, _) = night("character-changed");
    let agents = "claude/work model opus effort high, cursor";
    let skills = "with personal/charts without personal/pdf";
    done(
        &f,
        &["change", "k3x9", "--agents", agents, "--skills", skills],
    );
    let shown = done(&f, &["show", "k3x9"]);
    for kept in [agents, skills, "Ada doubts every number."] {
        assert!(shown.contains(kept), "{kept} in {shown}");
    }
    for (refused, status) in [
        (&["change", "nobody", "--name", "Bea"][..], 1),
        (&["retire", "nobody"], 1),
        (&["restore", "nobody"], 1),
        (&["change", "k3x9", "--name", " "], 1),
        (&["change", "k3x9", "--skills", "with personal/gone"], 1),
        (&["change", "k3x9", "--name", "Bea", "--agents", "opus"], 1),
        (&["change", "k3x9"], 2),
    ] {
        let mut args = vec!["character"];
        args.extend(refused);
        let (said, code) = ns(&f, &args);
        assert_eq!(code, status, "{refused:?}: {said}");
    }
    assert_eq!(done(&f, &["show", "k3x9"]), shown);

    done(
        &f,
        &["change", "k3x9", "--agents", "none", "--skills", "none"],
    );
    let emptied = done(&f, &["show", "k3x9"]);
    assert!(
        !emptied.contains("personal/") && !emptied.contains("opus"),
        "{emptied}"
    );
}

#[test]
fn a_character_retired_from_the_command_line_takes_no_work_until_it_is_restored() {
    let (f, _) = night("character-retired");
    let stands_in_the_way = || done(&f, &["list"]).contains("problem: ");
    f.file(
        "shifts/night/punch-list.md",
        &LIST.replace(r#"quick as "Zed" (z9z9)"#, "quick"),
    );
    assert!(!stands_in_the_way());
    done(&f, &["retire", "k3x9"]);
    assert!(stands_in_the_way());
    done(&f, &["restore", "k3x9"]);
    assert!(!stands_in_the_way());
}

#[test]
fn a_library_is_added_and_forgotten_from_the_command_line_and_a_character_keeps_its_skill() {
    let (f, _) = night("character-library");
    let folder = f.project.join(".home/team");
    skill(&folder.join("lint"), "lint", "LINT BODY");
    let folder = folder.display().to_string();
    let add = ["library", "add", "--name", "Team", "--path", &folder];
    let said = done(&f, &add);
    let id = said
        .lines()
        .find_map(|l| l.strip_prefix("ok library add "))
        .expect("its id");
    let lint = format!("{id}/lint");
    assert!(said.contains(&format!("skill\t{lint}\t")), "{said}");
    done(&f, &["change", "b2b2", "--skills", &format!("with {lint}")]);

    for refused in [
        &[
            "library",
            "add",
            "--name",
            "Other",
            "--path",
            &format!("{folder}/gone"),
        ][..],
        &["library", "remove", "nothing"],
    ] {
        let mut args = vec!["character"];
        args.extend(refused);
        let (said, code) = ns(&f, &args);
        assert_eq!(code, 1, "{refused:?}: {said}");
    }

    let said = done(&f, &["library", "remove", id]);
    assert!(said.contains(&lint) && said.contains("(b2b2)"), "{said}");
    assert!(!done(&f, &["all"]).contains(&lint));
    assert!(done(&f, &["show", "b2b2"]).contains(&lint));
    done(&f, &add);
    assert!(done(&f, &["all"]).contains(&lint), "it is offered again");
}
