//! `ns start-preflight` says how big the conversation Start runs in has grown, by its host's own
//! record of it, beside `shift.freshSessionAboveTokens`: above it, Start offers a fresh session
//! before anything else. A host whose record gives no reading gets no line, and the line never
//! changes whether the shift may arm. A yes parks each need an open item's elevation is denied
//! for, then starts the worker on the agent the offer named, told to load the nightshift skill and
//! to run `projects add` and the bind phase first. `ns start-shift` without `--background` stops
//! with the same offer before the shift moves or changes, unless it is told to make none.
//! When the owner stays, the morning page says how big the conversation was.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
#[cfg(unix)]
use std::time::{Duration, Instant};

use crate::support::{execute, Fixture};
use crate::workspace::{chosen, workspace};

/// The Claude Code session and the Codex thread the conversations below belong to.
const SESSION: &str = "0e6b6f0e-1111-4222-8333-444455556666";
const THREAD: &str = "019b2c3d-4e5f-7a8b-9c0d-1e2f3a4b5c6d";

const TEMPLATE: &str =
    include_str!("../../../../../plugins/nightshift/config/nightshift-rules-template.json");

/// The line a conversation whose last call read 195478 tokens, on claude-opus-5-5 at high effort,
/// gets above a threshold of 150000.
const ABOVE_150000: &str =
    "ok conversation-size 195478 tokens, above shift.freshSessionAboveTokens 150000: before \
    anything else, offer to start the shift in a fresh session in the background on model \
    claude-opus-5-5 at effort high, or to stay in this conversation";

/// The owner's policy for tonight, composed before Start: it froze the `shift` block, with a
/// threshold of 300000 in it, as a composition that copied the key would.
const COMPOSED_POLICY: &str = r#"{"schemaVersion":1,"shiftId":"9f2c40ab77e51d63","createdAt":"2026-12-12T00:00:00Z","source":"composition","deadlineEpoch":null,"verificationLevel":"final","toolingPolicy":"existing-tools","shift":{"hours":null,"isolation":"none","freshSessionAboveTokens":300000}}"#;

/// The call after those of the shared rollout in a long conversation, which takes the running total
/// past the window.
const PAST_THE_WINDOW: &str = r#"{"timestamp":"2026-12-20T09:05:40.000Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":283500,"cached_input_tokens":24300,"cache_write_input_tokens":40,"output_tokens":1500,"reasoning_output_tokens":460,"total_tokens":285000},"last_token_usage":{"input_tokens":259000,"cached_input_tokens":12500,"cache_write_input_tokens":0,"output_tokens":1000,"reasoning_output_tokens":300,"total_tokens":260000},"last_usage_includes_reasoning":false,"model_context_window":272000}}}"#;
/// The count Codex makes up when a request does not fit the window (upstream's
/// `fill_to_context_window`): every figure of the last call is 0 once the running total has reached
/// the window, as here.
const WINDOW_FILL: &str = r#"{"timestamp":"2026-12-20T09:06:00.000Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":0,"cached_input_tokens":0,"cache_write_input_tokens":0,"output_tokens":0,"reasoning_output_tokens":0,"total_tokens":272000},"last_token_usage":{"input_tokens":0,"cached_input_tokens":0,"cache_write_input_tokens":0,"output_tokens":0,"reasoning_output_tokens":0,"total_tokens":0},"model_context_window":272000}}}"#;
/// The count Codex makes up after it compacts the conversation: its estimate of what is left, with
/// every other figure 0 (upstream's `recompute_token_usage`).
const COMPACTED: &str = r#"{"timestamp":"2026-12-20T09:06:00.000Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":24500,"cached_input_tokens":11800,"cache_write_input_tokens":40,"output_tokens":500,"reasoning_output_tokens":160,"total_tokens":25000},"last_token_usage":{"input_tokens":0,"cached_input_tokens":0,"cache_write_input_tokens":0,"output_tokens":0,"reasoning_output_tokens":0,"total_tokens":4100},"last_usage_includes_reasoning":true,"model_context_window":272000}}}"#;

/// One of the host records the repository keeps as fixtures, from its folder `folder`.
fn record(folder: &str, name: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../tests/fixtures")
        .join(folder)
        .join(name);
    fs::read_to_string(&path).unwrap_or_else(|e| panic!("{} reads: {e}", path.display()))
}

fn git(dir: &Path, args: &[&str]) {
    let ok = Command::new("git")
        .args(args)
        .current_dir(dir)
        .env("GIT_AUTHOR_NAME", "T")
        .env("GIT_AUTHOR_EMAIL", "t@example.com")
        .env("GIT_COMMITTER_NAME", "T")
        .env("GIT_COMMITTER_EMAIL", "t@example.com")
        .output()
        .expect("git runs")
        .status
        .success();
    assert!(ok, "git {args:?}");
}

/// A workspace that is its own repository, with the shipped rules, `shift` set in their `shift`
/// block, and one shift whose punch list holds `items`.
fn site_with(name: &str, items: &str, shift: &[(&str, serde_json::Value)]) -> Fixture {
    let f = Fixture::new(name);
    f.file("state-version", "4\n");
    f.file(
        "shifts/night/punch-list.md",
        &format!("# Punch List — Bank import\n\n## Items\n\n{items}"),
    );
    let mut rules: serde_json::Value = serde_json::from_str(TEMPLATE).expect("the template");
    for (key, value) in shift {
        rules["shift"][*key] = value.clone();
    }
    f.file("rules.json", &format!("{rules:#}\n"));
    fs::write(f.project.join(".gitignore"), ".nightshift/\n").expect("an ignore");
    git(&f.project, &["init", "-q", "-b", "main"]);
    git(&f.project, &["add", ".gitignore"]);
    git(&f.project, &["commit", "-q", "-m", "start"]);
    f
}

fn site(name: &str, shift: &[(&str, serde_json::Value)]) -> Fixture {
    site_with(
        name,
        "- [ ] **1. Import the bank file.** <!-- id: aa11 -->\n",
        shift,
    )
}

fn home(f: &Fixture) -> PathBuf {
    f.project.join(".home")
}

/// Keep `text` as the Claude Code transcript of `SESSION`, where the host keeps it under the home.
fn claude_transcript(f: &Fixture, text: &str) {
    let path = home(f).join(format!(".claude/projects/-w-bank-import/{SESSION}.jsonl"));
    fs::create_dir_all(path.parent().expect("a folder")).expect("the project folder");
    fs::write(path, text).expect("the transcript");
}

/// Keep `text` as the owner's Claude Code settings, which a worker in the background reads too.
fn claude_settings(f: &Fixture, text: &str) {
    let path = home(f).join(".claude/settings.json");
    fs::create_dir_all(path.parent().expect("a folder")).expect("the settings folder");
    fs::write(path, text).expect("the settings");
}

/// Settings that let a worker in the background run its commands without asking first.
const GRANTED: &str = r#"{"permissions":{"defaultMode":"bypassPermissions"}}"#;

/// Keep `text` as the Codex rollout of `THREAD`, where the host keeps it under the home.
fn codex_rollout(f: &Fixture, text: &str) {
    let path = home(f).join(format!(
        ".codex/sessions/2026/12/20/rollout-2026-12-20T09-00-00-{THREAD}.jsonl"
    ));
    fs::create_dir_all(path.parent().expect("a folder")).expect("the day folder");
    fs::write(path, text).expect("the rollout");
}

/// What Start's preflight prints in `f` for `host`, with `named` in its environment, and its exit
/// status. Nothing else names a conversation, a project or a shift to it.
fn preflight(f: &Fixture, host: &str, named: &[(&str, &str)]) -> (String, i32) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ns"));
    command
        .args(["start-preflight", "--host", host, "--project"])
        .arg(&f.project)
        .current_dir(&f.project)
        .env("HOME", home(f))
        .env("XDG_CONFIG_HOME", home(f).join(".config"))
        .env_remove("NIGHTSHIFT_SHIFT")
        .env_remove("CLAUDE_PROJECT_DIR")
        .env_remove("CODEX_PROJECT_DIR")
        .env_remove("CLAUDE_CONFIG_DIR")
        .env_remove("CODEX_HOME")
        .env_remove("CLAUDE_CODE_SESSION_ID")
        .env_remove("CODEX_THREAD_ID")
        .envs(named.iter().copied());
    let (out, _, code) = execute(command, None);
    (out, code)
}

/// `ns start-shift` with `args` in `f`, with `named` in its environment. Nothing else names a
/// conversation, a project or a shift to it.
fn start_shift(f: &Fixture, args: &[&str], named: &[(&str, &str)]) -> (String, i32) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ns"));
    command
        .args(["start-shift", "--project"])
        .arg(&f.project)
        .args(args)
        .current_dir(&f.project)
        .env("HOME", home(f))
        .env("XDG_CONFIG_HOME", home(f).join(".config"))
        .env("PATH", crate::support::system_path(&home(f).join("bin")))
        .env("NS_BIN", env!("CARGO_BIN_EXE_ns"))
        .env("NIGHTSHIFT_PLUGIN_ROOT", crate::support::plugin_root())
        .env("NIGHTSHIFT_WORKER_SETTLE_SECONDS", "1")
        .env_remove("NIGHTSHIFT_SHIFT")
        .env_remove("CLAUDE_PROJECT_DIR")
        .env_remove("CODEX_PROJECT_DIR")
        .env_remove("CLAUDE_CONFIG_DIR")
        .env_remove("CODEX_HOME")
        .envs(named.iter().copied());
    let (out, err, code) = execute(command, None);
    (format!("{out}{err}"), code)
}

/// The size lines among what the preflight or the start printed.
fn size_lines(said: &str) -> Vec<&str> {
    said.lines()
        .filter(|l| l.starts_with("ok conversation-size "))
        .collect()
}

/// The size lines a Claude Code conversation with the fixture's transcript gets, in a site whose
/// rules set `shift` in their `shift` block, when its worker would run without asking first.
fn claude_line(name: &str, shift: &[(&str, serde_json::Value)]) -> Vec<String> {
    let f = site(name, shift);
    claude_settings(&f, GRANTED);
    claude_transcript(&f, &record("conversation", "claude-conversation.jsonl"));
    let (said, code) = preflight(&f, "claude", &[("CLAUDE_CODE_SESSION_ID", SESSION)]);
    assert_eq!(code, 0, "{said}");
    size_lines(&said).into_iter().map(str::to_owned).collect()
}

#[test]
fn a_conversation_above_the_default_threshold_is_offered_a_fresh_session_before_anything_else() {
    assert_eq!(
        claude_line("fresh-above", &[]),
        [ABOVE_150000],
        "the transcript's last call read 195478 tokens, on claude-opus-5-5 at high effort"
    );
}

/// A worker in the background has nobody to answer a prompt, so when the settings it reads grant it
/// nothing, its first prompt would stop it: Start offers a new chat instead.
#[test]
fn a_conversation_whose_worker_would_ask_first_is_offered_a_new_chat_instead_of_the_background() {
    let f = site("fresh-asks-first", &[]);
    claude_settings(&f, r#"{"theme":"dark"}"#);
    claude_transcript(&f, &record("conversation", "claude-conversation.jsonl"));
    let settings = home(&f).join(".claude/settings.json");
    let (said, code) = preflight(&f, "claude", &[("CLAUDE_CODE_SESSION_ID", SESSION)]);
    assert_eq!(code, 0, "{said}");
    assert_eq!(
        size_lines(&said),
        [format!(
            "ok conversation-size 195478 tokens, above shift.freshSessionAboveTokens 150000: \
            before anything else, offer to start the shift in a new chat instead of the \
            background, since a worker in the background would stop at its first prompt ({} grants \
            no headless permissions), or to stay in this conversation",
            settings.display()
        )],
        "{said}"
    );

    claude_settings(&f, GRANTED);
    let (said, code) = preflight(&f, "claude", &[("CLAUDE_CODE_SESSION_ID", SESSION)]);
    assert_eq!(code, 0, "{said}");
    assert_eq!(size_lines(&said), [ABOVE_150000], "{said}");
}

/// A site whose one shift's punch list names `main` as its Main agent.
fn main_shift(name: &str, main: &str) -> Fixture {
    let f = site(name, &[]);
    f.file(
        "shifts/night/punch-list.md",
        &format!(
            "# Punch List — Bank import\n\n## Shift\n\n- Main: {main}\n\n## Items\n\n\
             - [ ] **1. Import the bank file.** <!-- id: aa11 -->\n"
        ),
    );
    f
}

/// A shift whose punch list names `main` as its Main agent, with the owner's Claude Code settings
/// `settings`, and the size lines a Claude Code conversation gets for it.
fn main_line(name: &str, main: &str, settings: &str) -> (Fixture, Vec<String>) {
    let f = main_shift(name, main);
    claude_settings(&f, settings);
    claude_transcript(&f, &record("conversation", "claude-conversation.jsonl"));
    let (said, code) = preflight(&f, "claude", &[("CLAUDE_CODE_SESSION_ID", SESSION)]);
    assert_eq!(code, 0, "{said}");
    let lines = size_lines(&said).into_iter().map(str::to_owned).collect();
    (f, lines)
}

/// The agent `start-shift` says the shift in `f` comes to when it is given none of the
/// conversation's choices: no `--host`, `--model` or `--effort`. Without `--background` it starts
/// no worker, and says the agent first all the same.
fn main_chosen(f: &Fixture) -> String {
    let (said, code) = start_shift(f, &["--plan", "Bank import"], &[]);
    assert_eq!(code, 0, "{said}");
    said.lines()
        .find(|l| l.starts_with("ok main "))
        .unwrap_or_default()
        .to_owned()
}

/// The plan's Main line chooses who works the shift, as `start-shift` reads it with no `--host`:
/// the line names that agent, asks its own host whether a worker there would stop at a prompt, and
/// says to pass none of the conversation's choices, so the yes starts that agent. Staying would work
/// the shift on this conversation's host instead, so it offers no stay.
#[test]
fn an_offer_for_a_shift_whose_main_agent_is_on_another_host_names_that_agent() {
    let (f, lines) = main_line(
        "fresh-main-codex",
        "codex model gpt-5.5 effort high",
        r#"{"theme":"dark"}"#,
    );
    assert_eq!(
        main_chosen(&f),
        "ok main codex model gpt-5.5 effort high",
        "start-shift given none of the conversation's choices"
    );
    assert_eq!(
        lines,
        [
            "ok conversation-size 195478 tokens, above shift.freshSessionAboveTokens 150000: \
          before anything else, say that the plan's Main agent, codex model gpt-5.5 effort high, \
          works on another host than this conversation's, and start the shift in a fresh session \
          in the background - pass start-shift no --host, --model or --effort, so the plan's Main \
          line chooses the agent"
        ],
        "Codex's worker never asks first, whatever the Claude Code settings say"
    );
}

/// A Main agent on another host whose worker would stop at its first prompt: a new chat on that
/// host instead of the background, and still no stay.
#[test]
fn an_offer_for_a_shift_whose_main_agent_on_another_host_would_ask_first_is_a_new_chat_there() {
    let f = main_shift(
        "fresh-main-elsewhere-asks",
        "claude model claude-sonnet-5 effort low",
    );
    claude_settings(&f, r#"{"theme":"dark"}"#);
    codex_conversation(&f, None);
    let (said, code) = preflight(&f, "codex", &[("CODEX_THREAD_ID", THREAD)]);
    assert_eq!(code, 0, "{said}");
    assert_eq!(
        size_lines(&said),
        [format!(
            "ok conversation-size 200000 tokens, above shift.freshSessionAboveTokens 150000: \
            before anything else, say that the plan's Main agent, claude model claude-sonnet-5 \
            effort low, works on another host than this conversation's, and offer to start the \
            shift in a new chat on that host instead of the background, since a worker in the \
            background would stop at its first prompt ({} grants no headless permissions)",
            home(&f).join(".claude/settings.json").display()
        )],
        "{said}"
    );
}

#[test]
fn an_offer_for_a_shift_whose_main_agent_is_on_the_conversations_host_names_its_model() {
    let (_, lines) = main_line(
        "fresh-main-claude",
        "claude model claude-sonnet-5 effort low",
        GRANTED,
    );
    assert_eq!(
        lines,
        [
            "ok conversation-size 195478 tokens, above shift.freshSessionAboveTokens 150000: \
          before anything else, offer to start the shift in a fresh session in the background on \
          the plan's Main agent, claude model claude-sonnet-5 effort low, or to stay in this \
          conversation - pass start-shift no --host, --model or --effort, so the plan's Main line \
          chooses the agent"
        ],
        "the plan's model and effort, not the conversation's claude-opus-5-5 at high"
    );
}

/// `start-shift` passes over the conversation's choices only for the punch list's own Main line, not
/// for the agent the rules name by default, so with no Main line the offer is the conversation's.
#[test]
fn an_offer_for_a_shift_with_no_main_line_names_the_conversations_model_beside_a_rules_default() {
    let f = site("fresh-rules-agent", &[]);
    let path = f.project.join(".nightshift/rules.json");
    let mut rules: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&path).expect("the rules")).expect("their JSON");
    rules["agents"]["coordinator"]["host"] = "codex".into();
    rules["agents"]["coordinator"]["model"] = "gpt-5.5".into();
    rules["agents"]["coordinator"]["effort"] = "high".into();
    f.file("rules.json", &format!("{rules:#}\n"));
    claude_settings(&f, GRANTED);
    claude_transcript(&f, &record("conversation", "claude-conversation.jsonl"));
    let (said, code) = preflight(&f, "claude", &[("CLAUDE_CODE_SESSION_ID", SESSION)]);
    assert_eq!(code, 0, "{said}");
    assert_eq!(size_lines(&said), [ABOVE_150000], "{said}");
}

/// A stand-in Claude Code that keeps a copy of the shifts as it found them, the prompt it was given
/// and then its command line under the home, and stays a moment, as a worker that started does.
#[cfg(unix)]
const RECORDING_CLAUDE: &str = "[ \"$1\" = --version ] && exit 0
cp -R \"$HOME/../.nightshift/shifts\" \"$HOME/shifts-at-start\"
cat > \"$HOME/worker-prompt\"
printf '%s\\n' \"$@\" > \"$HOME/worker-args\"
sleep 3
";

/// The command line the stand-in worker was started with, once it has kept it.
#[cfg(unix)]
fn worker_args(f: &Fixture) -> String {
    let kept = home(f).join("worker-args");
    let deadline = Instant::now() + Duration::from_secs(10);
    while !kept.is_file() {
        assert!(Instant::now() < deadline, "no worker was started");
        std::thread::sleep(Duration::from_millis(100));
    }
    fs::read_to_string(kept).expect("the command line")
}

/// The prompt the stand-in worker was given, whole once it has kept its command line after it.
#[cfg(unix)]
fn worker_prompt(f: &Fixture) -> String {
    worker_args(f);
    fs::read_to_string(home(f).join("worker-prompt")).expect("the prompt")
}

/// A site where a start in the background can run: a stand-in Claude Code that keeps its command
/// line, settings that let it work without asking, and no watchman.
#[cfg(unix)]
fn ready_for_the_background(name: &str) -> Fixture {
    let f = site(name, &[]);
    let path = f.project.join(".nightshift/rules.json");
    let mut rules: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&path).expect("the rules")).expect("their JSON");
    rules["watchMinutes"] = 0.into();
    f.file("rules.json", &format!("{rules:#}\n"));
    claude_settings(&f, GRANTED);
    let bin = home(&f).join("bin");
    fs::create_dir_all(&bin).expect("a folder");
    crate::agents_gone::stand_in(&f, &bin.join("claude"), RECORDING_CLAUDE);
    f
}

/// What `start-shift --background` with `args` prints in `f`, and its exit status.
#[cfg(unix)]
fn start_in_the_background(f: &Fixture, args: &[&str]) -> (String, i32) {
    start_shift(f, &[args, &["--background"]].concat(), &[])
}

/// The yes to the offer: the model and effort the offer named reach the worker `start-shift` starts
/// in the background.
#[cfg(unix)]
#[test]
fn a_fresh_session_in_the_background_runs_on_the_model_and_effort_start_passes() {
    let f = ready_for_the_background("fresh-yes-model");
    f.file(
        "plans/bank-file/punch-list.md",
        "# Punch List — Bank file\n\n## Items\n\n- [ ] **1. Import the bank file.** <!-- id: bb22 -->\n",
    );
    let yes = [
        "--plan",
        "bank-file",
        "--host",
        "claude",
        "--model",
        "claude-opus-5-5",
        "--effort",
        "high",
    ];
    let (said, code) = start_in_the_background(&f, &yes);
    assert_eq!(code, 0, "{said}");
    let args = worker_args(&f);
    assert!(
        args.contains("--model\nclaude-opus-5-5\n") && args.contains("--effort\nhigh\n"),
        "{args}"
    );
}

/// The character Mo, who prefers no seat, kept in the app of the person `f` belongs to.
fn keep_mo(f: &Fixture) {
    let app = home(f).join(".config/nightshift/app");
    fs::create_dir_all(&app).expect("the app folder");
    let mo = serde_json::json!({
        "id": "m0m0", "createdAt": "2026-12-13T08:00:00.000Z", "name": "Mo",
        "instructions": "Mo keeps the plan in view.", "skills": [], "preferredSeats": [],
    });
    nightshift_infra::app_store::AppStore::open(&app)
        .and_then(|store| store.put_character("m0m0", &mo.to_string()))
        .expect("Mo is kept");
}

/// The yes meets the checks a start in the conversation meets: a phase that refuses stops the start
/// in the background, its refusal relayed, before any worker is started. An open-ended item leaves
/// nothing later to stop the worker; unreadable rules would also stop its launch.
#[cfg(unix)]
#[test]
fn a_fresh_session_whose_preflight_refuses_is_not_started() {
    let open_ended = "# Punch List — Bank import\n\n## Items\n\n\
                      - [ ] **1. Import the bank file.** <!-- id: aa11 -->\n  - Ending: open-ended\n";
    for (name, file, text, refusal) in [
        (
            "fresh-yes-open-ended",
            "shifts/night/punch-list.md",
            open_ended,
            "refuse deadline ",
        ),
        (
            "fresh-yes-unreadable",
            "rules.json",
            "{ \"watchMinutes\": 0,\n",
            "refuse rules ",
        ),
    ] {
        let f = ready_for_the_background(name);
        f.file(file, text);
        let (said, code) = start_in_the_background(&f, &["--shift", "night", "--host", "claude"]);
        assert_eq!(code, 1, "{said}");
        assert!(
            said.lines().any(|l| l.starts_with(refusal)),
            "the preflight's own refusal, relayed: {said}"
        );
        assert!(
            said.lines()
                .any(|l| l == "refuse preflight the shift was not started"),
            "{said}"
        );
        assert!(
            !home(&f).join("worker-args").exists(),
            "no worker was started: {said}"
        );
    }
}

/// A site ready for the background whose rules deny containers and global packages, with an item
/// that needs each beside one that needs neither.
#[cfg(unix)]
fn with_denied_needs(name: &str) -> Fixture {
    let f = ready_for_the_background(name);
    let path = f.project.join(".nightshift/rules.json");
    let mut rules: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&path).expect("the rules")).expect("their JSON");
    rules["elevation"]["containers"]["policy"] = "deny".into();
    rules["elevation"]["global-packages"]["policy"] = "deny".into();
    f.file("rules.json", &format!("{rules:#}\n"));
    f.file(
        "shifts/night/punch-list.md",
        "# Punch List — Bank import\n\n## Items\n\n\
         - [ ] **1. Import the bank file.** <!-- id: aa11 -->\n\
         - [ ] **2. Start the bank's test database.** <!-- id: bb22 -->\n  - Run `docker compose up -d`.\n\
         - [ ] **3. Install the statement parser.** <!-- id: cc33 -->\n  - Run `npm install -g bank-statement-parser`.\n",
    );
    f
}

/// The items `with_denied_needs` gives, by the names they are parked under.
#[cfg(unix)]
const DATABASE: &str = "2. Start the bank's test database.";
#[cfg(unix)]
const PARSER: &str = "3. Install the statement parser.";

/// A yes parks each need an open item's elevation is denied for, as `ns park-needs` parks it, says
/// so, and lists the gapped items in the shift log, before its worker starts: the worker finds both.
#[cfg(unix)]
#[test]
fn a_fresh_session_in_the_background_finds_the_denied_needs_parked() {
    let f = with_denied_needs("fresh-yes-needs");
    let (said, code) = start_in_the_background(&f, &["--shift", "night", "--host", "claude"]);
    assert_eq!(code, 0, "{said}");
    for parked in [
        format!("ok parked containers: {DATABASE}"),
        format!("ok parked global-packages: {PARSER}"),
    ] {
        assert!(said.lines().any(|l| l == parked), "{parked} in {said}");
    }
    worker_args(&f);
    let found = home(&f).join("shifts-at-start/night");
    let mut decisions: Vec<String> = fs::read_dir(found.join("inbox/decisions"))
        .expect("the decisions the worker found")
        .map(|file| {
            let text = fs::read_to_string(file.expect("a decision").path()).expect("its text");
            nightshift_domain::decision::bullet(&text)
        })
        .collect();
    decisions.sort();
    let entry = |category: &str, title: &str| {
        format!(
            "- **needs allowance: {category}** — item \"{title}\" needs the {category} elevation \
             category, which is denied for this shift. Default: parked, worked last if the owner \
             allows it before then.\n"
        )
    };
    assert_eq!(
        decisions,
        [
            entry("containers", DATABASE),
            entry("global-packages", PARSER)
        ]
    );
    let log = fs::read_to_string(found.join("runtime/shift-log.md"))
        .expect("the shift log the worker found");
    let gapped = format!(
        "parked for a denied elevation: {DATABASE} (containers); {PARSER} (global-packages)"
    );
    assert!(
        log.lines().any(|l| l.ends_with(&gapped)),
        "{gapped} in {log}"
    );
}

/// A need that cannot be parked stops the start in the background, the reason said, before any
/// worker is started.
#[cfg(unix)]
#[test]
fn a_fresh_session_whose_needs_cannot_be_parked_is_not_started() {
    let f = with_denied_needs("fresh-yes-unparked");
    let elsewhere = f.project.join("elsewhere");
    let inbox = f.project.join(".nightshift/shifts/night/inbox");
    for folder in [&elsewhere, &inbox] {
        fs::create_dir_all(folder).expect("a folder");
    }
    crate::support::symlink(&elsewhere, &inbox.join("decisions"));
    let (said, code) = start_in_the_background(&f, &["--shift", "night", "--host", "claude"]);
    assert_eq!(code, 1, "{said}");
    assert!(
        said.lines().any(|l| l.starts_with("refuse parking-lot ")
            && l.ends_with("the decisions folder is a link")),
        "{said}"
    );
    assert!(
        !home(&f).join("worker-args").exists(),
        "no worker was started: {said}"
    );
}

/// A stand-in Claude Code that keeps each prompt it is given and fails, so a watchman that revives
/// the shift tries a resumed session and then a fresh one.
#[cfg(unix)]
const FAILING_CLAUDE: &str = "[ \"$1\" = --version ] && exit 0
[ \"$1\" = agents ] && { echo '[]'; exit 0; }
printf '%s\\n===\\n' \"$(cat)\" >> \"$HOME/orders\"
exit 1
";

/// What `ns watchman` says when it wakes once on the night shift of `f`, retrying at once.
#[cfg(unix)]
fn wake_the_watchman(f: &Fixture) -> String {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ns"));
    command
        .args(["watchman", "--host", "claude", "--interval", "20"])
        .args(["--max-wakes", "1", "--project"])
        .arg(&f.project)
        .current_dir(&f.project)
        .env("HOME", home(f))
        .env("XDG_CONFIG_HOME", home(f).join(".config"))
        .env("PATH", crate::support::system_path(&home(f).join("bin")))
        .env("NS_BIN", env!("CARGO_BIN_EXE_ns"))
        .env("NIGHTSHIFT_PLUGIN_ROOT", crate::support::plugin_root())
        .env("NIGHTSHIFT_SHIFT", "night")
        .env("NIGHTSHIFT_WATCH_SLEEP", "0")
        .env("NIGHTSHIFT_WATCH_RETRY", "0 0")
        .env("CLAUDE_CONFIG_DIR", home(f).join(".claude"))
        .env_remove("CLAUDE_PROJECT_DIR")
        .env_remove("CODEX_PROJECT_DIR")
        .env_remove("CODEX_HOME");
    let (out, err, _) = execute(command, None);
    format!("{out}{err}")
}

/// The worker a yes starts opens as Start goes on in a conversation: with the nightshift skill, by the
/// name its host lists it under, or by its file where the host lists none or only names the file, then
/// what Start runs before the first item, the project put on the list and the bind phase, each a shell
/// call of its own. A worker the watchman revives, resumed or fresh, is not told them again.
#[cfg(unix)]
#[test]
fn a_fresh_session_in_the_background_opens_with_the_skill_projects_add_and_the_bind_phase() {
    let f = ready_for_the_background("fresh-yes-opening");
    let (said, code) = start_in_the_background(&f, &["--shift", "night", "--host", "claude"]);
    assert_eq!(code, 0, "{said}");
    let plugin = crate::support::plugin_root();
    let skill = plugin.join("skills/nightshift/SKILL.md");
    assert!(skill.is_file(), "{}", skill.display());
    let ns = format!("\"{}/runtime/ns\"", plugin.display());
    let opening = format!(
        " Load the nightshift:nightshift skill first and follow it. Where this host lists no skill of \
         that name, or lists it as a file to open, read the whole of \"{}\" instead, in a call of its \
         own. Before the first item, run {ns} projects add, then {ns} start-preflight --phase bind, \
         each as a shell call of its own. When the bind refuses, stop there, and do not start the \
         shift again. A warn line is no refusal: go on to the first item, whatever the explain line \
         after it says.",
        skill.display()
    );
    let prompt = worker_prompt(&f);
    assert!(prompt.contains(&opening), "{opening} in {prompt}");

    let pid = said
        .lines()
        .find_map(|l| {
            l.strip_prefix("ok worker started for night (pid ")?
                .strip_suffix(')')
        })
        .expect("the worker's process");
    let deadline = Instant::now() + Duration::from_secs(10);
    while nightshift_infra::process::pid_alive(pid) == nightshift_infra::process::Alive::Yes {
        assert!(Instant::now() < deadline, "the worker never ended");
        std::thread::sleep(Duration::from_millis(100));
    }
    crate::agents_gone::stand_in(&f, &home(&f).join("bin/claude"), FAILING_CLAUDE);
    let woke = wake_the_watchman(&f);
    let orders = fs::read_to_string(home(&f).join("orders")).unwrap_or_default();
    let orders: Vec<&str> = orders.split("===\n").filter(|o| !o.is_empty()).collect();
    let [resumed, .., fresh] = orders.as_slice() else {
        panic!("{orders:?} {woke}");
    };
    assert!(
        resumed.contains("You were cut off mid-work") && fresh.contains("Resume the nightshift."),
        "{orders:?}"
    );
    for revived in [resumed, fresh] {
        assert!(
            !revived.contains("nightshift skill")
                && !revived.contains("SKILL.md")
                && !revived.contains("projects add")
                && !revived.contains("--phase bind"),
            "{revived}"
        );
    }
}

/// With the plugin's folder not known, there is no `ns` to name, so the worker a yes starts is told
/// no opening.
#[cfg(unix)]
#[test]
fn a_fresh_session_whose_plugin_folder_is_not_known_is_told_no_opening() {
    let f = ready_for_the_background("fresh-yes-no-plugin");
    let yes = ["--shift", "night", "--host", "claude", "--background"];
    let (said, code) = start_shift(&f, &yes, &[("NIGHTSHIFT_PLUGIN_ROOT", "")]);
    assert_eq!(code, 0, "{said}");
    let prompt = worker_prompt(&f);
    assert!(
        !prompt.contains("nightshift skill")
            && !prompt.contains("SKILL.md")
            && !prompt.contains("projects add")
            && !prompt.contains("--phase bind"),
        "{prompt}"
    );
}

#[test]
fn rules_that_name_no_threshold_offer_a_fresh_session_above_150000() {
    let f = site("fresh-no-threshold", &[]);
    let mut rules: serde_json::Value = serde_json::from_str(TEMPLATE).expect("the template");
    rules["shift"]
        .as_object_mut()
        .expect("the shift block")
        .remove("freshSessionAboveTokens");
    f.file("rules.json", &format!("{rules:#}\n"));
    claude_settings(&f, GRANTED);
    claude_transcript(&f, &record("conversation", "claude-conversation.jsonl"));
    let (said, code) = preflight(&f, "claude", &[("CLAUDE_CODE_SESSION_ID", SESSION)]);
    assert_eq!(code, 0, "{said}");
    assert_eq!(size_lines(&said), [ABOVE_150000], "{said}");
}

#[test]
fn a_conversation_within_the_owners_threshold_is_offered_nothing() {
    assert_eq!(
        claude_line(
            "fresh-within",
            &[("freshSessionAboveTokens", 300_000.into())]
        ),
        ["ok conversation-size 195478 tokens, within shift.freshSessionAboveTokens 300000"]
    );
}

#[test]
fn a_conversation_exactly_at_the_threshold_is_within_it() {
    assert_eq!(
        claude_line("fresh-at", &[("freshSessionAboveTokens", 195_478.into())]),
        ["ok conversation-size 195478 tokens, within shift.freshSessionAboveTokens 195478"]
    );
}

#[test]
fn a_threshold_of_0_never_offers_a_fresh_session() {
    assert_eq!(
        claude_line("fresh-zero", &[("freshSessionAboveTokens", 0.into())]),
        [
            "ok conversation-size 195478 tokens; shift.freshSessionAboveTokens is 0, so no fresh \
          session is offered"
        ]
    );
}

/// The threshold is read from the rules when Start runs: the owner lowered it to 100000 after a
/// policy for tonight froze 300000, and the owner's value is the one that holds.
#[test]
fn the_owners_threshold_holds_beside_a_policy_composed_for_tonight() {
    let f = site(
        "fresh-composed",
        &[("freshSessionAboveTokens", 100_000.into())],
    );
    f.file("shifts/night/runtime/shift-policy.json", COMPOSED_POLICY);
    claude_settings(&f, GRANTED);
    claude_transcript(&f, &record("conversation", "claude-conversation.jsonl"));
    let (said, code) = preflight(&f, "claude", &[("CLAUDE_CODE_SESSION_ID", SESSION)]);
    assert_eq!(code, 0, "{said}");
    assert!(
        said.contains("ok policy "),
        "the composed policy is read: {said}"
    );
    assert_eq!(
        size_lines(&said),
        [
            "ok conversation-size 195478 tokens, above shift.freshSessionAboveTokens 100000: \
          before anything else, offer to start the shift in a fresh session in the background on \
          model claude-opus-5-5 at effort high, or to stay in this conversation"
        ],
        "{said}"
    );
}

#[test]
fn a_shell_that_names_no_conversation_or_one_with_no_record_gets_no_size_line() {
    let f = site("fresh-unnamed", &[]);
    claude_transcript(&f, &record("conversation", "claude-conversation.jsonl"));
    let (said, code) = preflight(&f, "claude", &[]);
    assert_eq!(code, 0, "{said}");
    assert_eq!(
        size_lines(&said),
        Vec::<&str>::new(),
        "no variable names the session"
    );
    let other = "4f1d2c3b-1111-4222-8333-444455556666";
    let (said, code) = preflight(&f, "claude", &[("CLAUDE_CODE_SESSION_ID", other)]);
    assert_eq!(code, 0, "{said}");
    assert_eq!(
        size_lines(&said),
        Vec::<&str>::new(),
        "no transcript of that session"
    );
}

#[test]
fn the_size_line_changes_no_exit_status() {
    let f = site("fresh-status", &[]);
    claude_transcript(&f, &record("conversation", "claude-conversation.jsonl"));
    let (said, read) = preflight(&f, "claude", &[("CLAUDE_CODE_SESSION_ID", SESSION)]);
    assert_eq!(size_lines(&said).len(), 1, "{said}");
    let (said, unread) = preflight(&f, "claude", &[]);
    assert_eq!(size_lines(&said).len(), 0, "{said}");
    assert_eq!((read, unread), (0, 0), "with and without a reading");
}

#[test]
fn a_codex_conversation_is_read_from_its_rollout() {
    let f = site("fresh-codex", &[]);
    codex_rollout(&f, &record("conversation", "codex-conversation.jsonl"));
    let (said, code) = preflight(&f, "codex", &[("CODEX_THREAD_ID", THREAD)]);
    assert_eq!(code, 0, "{said}");
    assert_eq!(
        size_lines(&said),
        ["ok conversation-size 12500 tokens, within shift.freshSessionAboveTokens 150000"],
        "the rollout's last call read 12500 tokens, its cache included"
    );
}

/// Keep as the Codex rollout of `THREAD` a conversation whose one call read 200000 tokens, after the
/// turn line `turn`, or one that describes no turn.
fn codex_conversation(f: &Fixture, turn: Option<&str>) {
    let session = r#"{"timestamp":"2026-12-20T09:00:00.000Z","type":"session_meta","payload":{"id":"019b2c3d-4e5f-7a8b-9c0d-1e2f3a4b5c6d","cwd":"/w/bank-import","originator":"codex_cli_rs"}}"#;
    let call = r#"{"timestamp":"2026-12-20T09:00:05.000Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":200000,"cached_input_tokens":180000,"cache_write_input_tokens":0,"output_tokens":900,"reasoning_output_tokens":300,"total_tokens":200900},"last_token_usage":{"input_tokens":200000,"cached_input_tokens":180000,"cache_write_input_tokens":0,"output_tokens":900,"reasoning_output_tokens":300,"total_tokens":200900},"last_usage_includes_reasoning":false,"model_context_window":272000}}}"#;
    let rollout: Vec<&str> = [Some(session), turn, Some(call)]
        .into_iter()
        .flatten()
        .collect();
    codex_rollout(f, &rollout.join("\n"));
}

/// The size lines of a Codex conversation whose one call read 200000 tokens, after the turn line
/// `turn`, or in a rollout that describes no turn.
fn codex_offer(name: &str, turn: Option<&str>) -> Vec<String> {
    let f = site(name, &[]);
    codex_conversation(&f, turn);
    let (said, code) = preflight(&f, "codex", &[("CODEX_THREAD_ID", THREAD)]);
    assert_eq!(code, 0, "{said}");
    size_lines(&said).into_iter().map(str::to_owned).collect()
}

/// The offer names what the record gives and says to ask the owner for the rest.
#[test]
fn an_offer_whose_record_names_no_effort_says_to_ask_the_owner_for_it() {
    let turn = r#"{"timestamp":"2026-12-20T09:00:01.000Z","type":"turn_context","payload":{"cwd":"/w/bank-import","approval_policy":"on-request","model":"gpt-5.5","summary":"auto"}}"#;
    assert_eq!(
        codex_offer("fresh-codex-no-effort", Some(turn)),
        [
            "ok conversation-size 200000 tokens, above shift.freshSessionAboveTokens 150000: \
          before anything else, offer to start the shift in a fresh session in the background on \
          model gpt-5.5, or to stay in this conversation - ask the owner for the effort, which \
          the conversation's record does not name"
        ]
    );
}

#[test]
fn an_offer_whose_record_names_no_model_says_to_ask_the_owner_for_it() {
    let turn = r#"{"timestamp":"2026-12-20T09:00:01.000Z","type":"turn_context","payload":{"cwd":"/w/bank-import","approval_policy":"on-request","effort":"high","summary":"auto"}}"#;
    assert_eq!(
        codex_offer("fresh-codex-no-model", Some(turn)),
        [
            "ok conversation-size 200000 tokens, above shift.freshSessionAboveTokens 150000: \
          before anything else, offer to start the shift in a fresh session in the background at \
          effort high, or to stay in this conversation - ask the owner for the model, which the \
          conversation's record does not name"
        ]
    );
}

#[test]
fn an_offer_whose_record_names_neither_says_to_ask_the_owner_for_both() {
    assert_eq!(
        codex_offer("fresh-codex-no-turn", None),
        [
            "ok conversation-size 200000 tokens, above shift.freshSessionAboveTokens 150000: \
          before anything else, offer to start the shift in a fresh session in the background, or \
          to stay in this conversation - ask the owner for the model and the effort, which the \
          conversation's record does not name"
        ]
    );
}

/// A rollout with a running total alone, and one whose last count the host made up after a window
/// fill or a compaction, say nothing of the conversation as it is now.
#[test]
fn a_codex_rollout_with_no_call_of_its_own_last_gets_no_size_line() {
    let whole = record("conversation", "codex-conversation.jsonl");
    for (name, rollout) in [
        (
            "fresh-codex-total",
            record("usage", "codex-turn-model.jsonl"),
        ),
        (
            "fresh-codex-fill",
            format!("{whole}{PAST_THE_WINDOW}\n{WINDOW_FILL}\n"),
        ),
        ("fresh-codex-compacted", format!("{whole}{COMPACTED}\n")),
    ] {
        let f = site(name, &[]);
        codex_rollout(&f, &rollout);
        let (said, code) = preflight(&f, "codex", &[("CODEX_THREAD_ID", THREAD)]);
        assert_eq!(code, 0, "{name}: {said}");
        assert_eq!(size_lines(&said), Vec::<&str>::new(), "{name}");
    }
}

/// A preflight that refused arms nothing, so it offers nothing either, whether it refused an item's
/// deadline, the Coordinator's character, or, last in the phase, a gate of a workspace that names
/// none of its repositories.
#[test]
fn a_refusing_preflight_offers_no_fresh_session() {
    let open_ended = site_with(
        "fresh-refused",
        "- [ ] **1. Watch the bank feed.** <!-- id: aa11 -->\n  - Ending: open-ended\n",
        &[],
    );
    let no_character = site("fresh-refused-character", &[]);
    no_character.file(
        "shifts/night/punch-list.md",
        "# Punch List — Bank import\n\n## Shift\n\n- Main: claude as \"Rosa\" (r7s2)\n\n## Items\n\n\
         - [ ] **1. Import the bank file.** <!-- id: aa11 -->\n",
    );
    let (gate_unnamed, at) = workspace("fresh-refused-gates");
    chosen(&gate_unnamed, &at);
    gate_unnamed.file(
        "shifts/night/punch-list.md",
        "# Punch List — Bank import\n\n## Gates\n\n- wbe: `npm test`\n\n## Items\n\n\
         - [ ] **1. Import the bank file.** <!-- id: aa11 -->\n",
    );
    for (f, refusal) in [
        (open_ended, "refuse deadline "),
        (
            no_character,
            "refuse character Coordinator: there is no character Rosa (r7s2)",
        ),
        (gate_unnamed, "refuse gates wbe"),
    ] {
        claude_transcript(&f, &record("conversation", "claude-conversation.jsonl"));
        let (said, code) = preflight(&f, "claude", &[("CLAUDE_CODE_SESSION_ID", SESSION)]);
        assert_eq!(code, 1, "{said}");
        assert!(said.contains(refusal), "{said}");
        assert_eq!(size_lines(&said), Vec::<&str>::new(), "{refusal}: {said}");
    }
}

/// Cursor's shell names no conversation, and the core reads no figures of Antigravity's.
#[test]
fn cursor_and_antigravity_get_no_size_line() {
    let f = site("fresh-other-hosts", &[]);
    claude_transcript(&f, &record("conversation", "claude-conversation.jsonl"));
    codex_rollout(&f, &record("conversation", "codex-conversation.jsonl"));
    let named = [
        ("CLAUDE_CODE_SESSION_ID", SESSION),
        ("CODEX_THREAD_ID", THREAD),
    ];
    for host in ["cursor", "antigravity"] {
        let (said, _) = preflight(&f, host, &named);
        assert_eq!(size_lines(&said), Vec::<&str>::new(), "{host}: {said}");
    }
}

/// How the same start takes each answer to the conversation's own offer, on a plan that waits.
const ANSWERS: &str =
    "ok next the plan has not moved: run this again with --background --model claude-opus-5-5 \
    --effort high for the fresh session, or with --no-offer to stay";

/// The same for an agent the plan or the command chose.
const ANSWERS_AS_CHOSEN: &str =
    "ok next the plan has not moved: run this again with --background for the fresh session, or \
    with --no-offer to stay";

/// The Claude Code conversation the starts below run in.
const IN_CLAUDE: &[(&str, &str)] = &[
    ("NIGHTSHIFT_HOST", "claude"),
    ("CLAUDE_CODE_SESSION_ID", SESSION),
];

/// A plan called Bank file with one open item, whose Shift section says `shift`.
fn bank_file(shift: &str) -> String {
    format!(
        "# Punch List — Bank file\n\n## Shift\n\n{shift}\n\n## Items\n\n\
         - [ ] **1. Import the bank file.** <!-- id: bb22 -->\n"
    )
}

/// In `f`, the plan Bank file waits, and the Claude Code conversation holds 195478 tokens, with
/// settings that let a worker in the background run without asking.
fn with_a_waiting_plan(f: &Fixture, shift: &str) {
    f.file("plans/bank-file/punch-list.md", &bank_file(shift));
    claude_settings(f, GRANTED);
    claude_transcript(f, &record("conversation", "claude-conversation.jsonl"));
}

fn waiting(name: &str, shift: &str) -> Fixture {
    let f = site(name, &[]);
    with_a_waiting_plan(&f, shift);
    f
}

/// The plan Bank file, started in the conversation that holds 195478 tokens, with `more` on the
/// command, and paused.
fn paused(name: &str, more: &[&str]) -> Fixture {
    let f = waiting(name, "");
    start_and_pause(&f, more);
    f
}

fn start_and_pause(f: &Fixture, more: &[&str]) {
    let stay = [&BANK_FILE_HERE[..], &["--no-offer"], more].concat();
    let (said, code) = start_shift(f, &stay, IN_CLAUDE);
    assert_eq!(code, 0, "{said}");
    f.file("shifts/bank-file/STOP", "");
}

/// Every path under `.nightshift/` with what it holds, then the project's branches and worktrees.
/// Start's checks make the empty folders that worktrees and start locks go in, so those two count
/// by what they hold.
fn kept(f: &Fixture) -> Vec<String> {
    fn walk(dir: &Path, into: &mut Vec<String>) {
        let mut entries: Vec<PathBuf> = fs::read_dir(dir)
            .expect("a folder")
            .map(|e| e.expect("an entry").path())
            .collect();
        entries.sort();
        for path in entries {
            if path.is_dir() {
                into.push(format!("{}/", path.display()));
                walk(&path, into);
            } else {
                let bytes = fs::read(&path).expect("a file");
                into.push(format!(
                    "{}\n{}",
                    path.display(),
                    String::from_utf8_lossy(&bytes)
                ));
            }
        }
    }
    let state = f.project.join(".nightshift");
    for made in ["worktrees", "runtime/starting"] {
        fs::create_dir_all(state.join(made)).expect("a folder");
    }
    let mut all = Vec::new();
    walk(&state, &mut all);
    for args in [
        ["branch", "--list", "--all"],
        ["worktree", "list", "--porcelain"],
    ] {
        let out = Command::new("git")
            .args(args)
            .current_dir(&f.project)
            .output()
            .expect("git runs");
        all.push(String::from_utf8_lossy(&out.stdout).into_owned());
    }
    all
}

/// What a start with `args` prints when it exits with `status` and leaves the project as it was.
fn untouched(f: &Fixture, args: &[&str], named: &[(&str, &str)], status: i32) -> Vec<String> {
    let before = kept(f);
    let (said, code) = start_shift(f, args, named);
    assert_eq!(code, status, "{said}");
    let after = kept(f);
    let changed: Vec<&String> = before
        .iter()
        .filter(|was| !after.contains(was))
        .chain(after.iter().filter(|is| !before.contains(is)))
        .collect();
    assert_eq!(changed, Vec::<&String>::new(), "{said}");
    said.lines().map(str::to_owned).collect()
}

/// What a start with `args` prints when it stops with the offer: exit 3, `ok` lines only, and the
/// project as it was.
fn stopped(f: &Fixture, args: &[&str], named: &[(&str, &str)]) -> Vec<String> {
    let lines = untouched(f, args, named, 3);
    assert!(lines.iter().all(|l| l.starts_with("ok ")), "{lines:?}");
    lines
}

const BANK_FILE: [&str; 2] = ["--plan", "bank-file"];
const BANK_FILE_HERE: [&str; 4] = ["--plan", "bank-file", "--host", "claude"];

/// `start-shift` in a conversation above the threshold runs its checks, then stops with the offer
/// before the plan moves, and does so as often as it is asked.
#[test]
fn a_plan_started_in_a_conversation_above_the_threshold_is_offered_a_fresh_session_unmoved() {
    let f = waiting("fresh-start-offer", "");
    for asked in ["first", "again"] {
        assert_eq!(
            stopped(&f, &BANK_FILE_HERE, IN_CLAUDE),
            [ABOVE_150000, ANSWERS],
            "{asked}"
        );
    }
}

/// The owner stays: the same start goes on in this conversation, with no word of its size.
#[test]
fn a_start_told_to_make_no_offer_moves_the_plan_and_goes_on_here() {
    let f = waiting("fresh-start-stay", "");
    let (said, code) = start_shift(
        &f,
        &[&BANK_FILE_HERE[..], &["--no-offer"]].concat(),
        IN_CLAUDE,
    );
    assert_eq!(code, 0, "{said}");
    assert!(said.lines().any(|l| l == "ok shift bank-file"), "{said}");
    assert_eq!(size_lines(&said), Vec::<&str>::new(), "{said}");
    assert!(
        !f.project.join(".nightshift/plans/bank-file").exists(),
        "{said}"
    );
}

/// The owner takes the fresh session: the same start with what the answer adds starts the worker,
/// with no word of the conversation's size. `--no-offer` beside `--background` changes nothing.
#[cfg(unix)]
#[test]
fn a_start_in_the_background_makes_no_offer_and_starts_the_worker() {
    for (name, more) in [
        ("fresh-start-yes", &[][..]),
        ("fresh-start-yes-no-offer", &["--no-offer"][..]),
    ] {
        let f = ready_for_the_background(name);
        with_a_waiting_plan(&f, "");
        let answer = [
            "--background",
            "--model",
            "claude-opus-5-5",
            "--effort",
            "high",
        ];
        let (said, code) = start_shift(
            &f,
            &[&BANK_FILE_HERE[..], &answer[..], more].concat(),
            IN_CLAUDE,
        );
        assert_eq!(code, 0, "{said}");
        assert_eq!(size_lines(&said), Vec::<&str>::new(), "{said}");
        let args = worker_args(&f);
        assert!(
            args.contains("--model\nclaude-opus-5-5\n") && args.contains("--effort\nhigh\n"),
            "{args}"
        );
    }
}

/// With nothing to offer the start goes on as it does in any conversation, and says nothing of the
/// size: no conversation is named, it is within the threshold, or the threshold is 0, in the team's
/// rules or in the member settings this start selects.
#[test]
fn a_start_with_nothing_to_offer_moves_the_plan_without_a_word_of_the_size() {
    let unnamed = &IN_CLAUDE[..1];
    let threshold = |tokens: u64| [("freshSessionAboveTokens", tokens.into())];
    for (f, named, settings) in [
        (site("fresh-start-unnamed", &[]), unnamed, &[][..]),
        (
            site("fresh-start-within", &threshold(300_000)),
            IN_CLAUDE,
            &[],
        ),
        (site("fresh-start-zero", &threshold(0)), IN_CLAUDE, &[]),
        (
            site("fresh-start-member", &[]),
            IN_CLAUDE,
            &["--settings", "mina"],
        ),
    ] {
        with_a_waiting_plan(&f, "");
        f.file(
            "settings/mina.json",
            r#"{"shift":{"freshSessionAboveTokens":0}}"#,
        );
        let (said, code) = start_shift(&f, &[&BANK_FILE_HERE[..], settings].concat(), named);
        assert_eq!(code, 0, "{said}");
        assert!(said.lines().any(|l| l == "ok shift bank-file"), "{said}");
        assert_eq!(size_lines(&said), Vec::<&str>::new(), "{said}");
    }
}

/// Rules files are laid over each other, and the narrowest that names a threshold decides: the
/// shift's own, then the member settings this start names, then the team's.
#[test]
fn the_threshold_is_the_shifts_own_before_the_member_settings_a_start_names() {
    let f = waiting("fresh-start-own-threshold", "");
    let sets = |file: &str, tokens: u64| {
        let path = f.project.join(".nightshift").join(file);
        let text = fs::read_to_string(path).unwrap_or_else(|_| "{}".to_owned());
        let mut rules: serde_json::Value = serde_json::from_str(&text).expect("the rules' JSON");
        rules["shift"]["freshSessionAboveTokens"] = tokens.into();
        f.file(file, &format!("{rules:#}\n"));
    };
    let with_mina = [&BANK_FILE_HERE[..], &["--settings", "mina"]].concat();
    let size_and_exit = || {
        let (said, code) = start_shift(&f, &with_mina, IN_CLAUDE);
        let lines: Vec<String> = size_lines(&said).into_iter().map(str::to_owned).collect();
        (lines, code)
    };
    let offered = (vec![ABOVE_150000.replace("150000", "160000")], 3);
    sets("settings/mina.json", 160_000);
    assert_eq!(size_and_exit(), offered, "the member's over the team's");
    start_and_pause(&f, &["--settings", "mina"]);
    sets("settings/mina.json", 300_000);
    sets("shifts/bank-file/rules.json", 160_000);
    assert_eq!(
        size_and_exit(),
        offered,
        "the shift's own over the member's"
    );
    sets("settings/mina.json", 160_000);
    sets("shifts/bank-file/rules.json", 300_000);
    assert_eq!(
        size_and_exit(),
        (Vec::new(), 0),
        "a shift's own above the size"
    );
}

/// A plan any check refuses gets the refusal and no offer, whether `start-shift` checks it itself
/// or its preflight does.
#[test]
fn a_plan_that_is_refused_is_offered_nothing() {
    let nothing_open = bank_file("").replace("- [ ]", "- [x]");
    for (name, file, text, refusal) in [
        (
            "fresh-start-no-item",
            "plans/bank-file/punch-list.md",
            nothing_open.as_str(),
            "refuse plan bank-file has no open item",
        ),
        (
            "fresh-start-unreadable",
            "rules.json",
            "{ \"watchMinutes\": 0,\n",
            "refuse rules ",
        ),
    ] {
        let f = waiting(name, "");
        f.file(file, text);
        let (said, code) = start_shift(&f, &BANK_FILE_HERE, IN_CLAUDE);
        assert_eq!(code, 1, "{said}");
        assert!(said.contains(refusal), "{said}");
        assert_eq!(size_lines(&said), Vec::<&str>::new(), "{said}");
    }
}

/// A shift that was started and is paused stops the same way, named as a shift or by its plan,
/// before the start writes anything of it.
#[test]
fn a_paused_shift_is_offered_a_fresh_session_before_anything_of_it_changes() {
    let f = waiting("fresh-start-paused", "");
    let stay = [&BANK_FILE_HERE[..], &["--no-offer"]].concat();
    let (said, code) = start_shift(&f, &stay, IN_CLAUDE);
    assert_eq!(code, 0, "{said}");
    f.file("shifts/bank-file/STOP", "");
    let paused = [
        "ok shift bank-file",
        ABOVE_150000,
        "ok next the shift was not started: run this again with --background --model \
         claude-opus-5-5 --effort high for the fresh session, or with --no-offer to stay",
    ];
    // Each would write something of the shift: the member settings it works with, and its new end.
    f.file("settings/mina.json", "{}");
    let more = ["--host", "claude", "--settings", "mina", "--hours", "5"];
    for by in [["--shift", "bank-file"], BANK_FILE] {
        let args = [&by[..], &more].concat();
        assert_eq!(stopped(&f, &args, IN_CLAUDE), paused, "{by:?}");
    }
    let (said, code) = start_shift(&f, &stay, IN_CLAUDE);
    assert_eq!(code, 0, "{said}");
    assert_eq!(size_lines(&said), Vec::<&str>::new(), "{said}");
}

/// A shift with no open item has nothing to start in a fresh session, so its start is offered none
/// and goes on: a shift whose items or whole text were removed after it started goes on, and the
/// start's own checks refuse one that has lost its list or never had an item.
#[test]
fn a_shift_with_no_open_item_is_offered_nothing_and_meets_the_starts_own_checks() {
    let list = "shifts/bank-file/punch-list.md";
    let removed = paused("fresh-start-items-removed", &[]);
    removed.file(list, "# Punch List — Bank file\n\n## Items\n");
    let emptied = paused("fresh-start-list-emptied", &[]);
    emptied.file(list, "\n");
    let without_list = paused("fresh-start-list-lost", &[]);
    fs::remove_file(without_list.project.join(".nightshift").join(list)).expect("the list goes");
    let never_started = site_with("fresh-start-never-an-item", "", &[]);
    claude_settings(&never_started, GRANTED);
    claude_transcript(
        &never_started,
        &record("conversation", "claude-conversation.jsonl"),
    );
    let said = [
        (removed, "bank-file"),
        (emptied, "bank-file"),
        (without_list, "bank-file"),
        (never_started, "night"),
    ]
    .map(|(f, shift)| {
        let (said, code) = start_shift(&f, &["--shift", shift, "--host", "claude"], IN_CLAUDE);
        let told = ["warn ", "refuse ", "ok conversation-size "];
        let mut lines: Vec<String> = said
            .lines()
            .filter(|l| told.iter().any(|kind| l.starts_with(kind)))
            .map(str::to_owned)
            .collect();
        lines.push(format!("exit {code}"));
        lines
    });
    let nothing_open =
        "warn punch-list empty and nothing is staged - Setup, Hunt, or a hand-written \
                        item is the next step";
    let another_list = "refuse shift bank-file already holds another punch list";
    assert_eq!(
        said,
        [
            vec![nothing_open, "exit 0"],
            vec![nothing_open, "exit 0"],
            vec![another_list, "exit 1"],
            vec![
                nothing_open,
                "warn snapshot none recorded - the punch list has no open item to hold a shift to",
                "refuse worktree no shift policy to name the worktree after",
                "refuse worktree the shift has no worktree",
                "exit 1"
            ],
        ]
    );
}

const PAST: [&str; 2] = ["--until", "2026-01-01T00:00"];
const REFUSED_END: [&str; 2] = [
    "refuse length the shift cannot end at that time",
    "repair name a time still to come",
];

/// An end that has passed refuses the start whichever way it goes on, so the owner is told so and
/// asked nothing, while the plan still waits.
#[test]
fn a_waiting_plan_given_an_end_that_has_passed_is_refused_before_any_offer() {
    let f = waiting("fresh-refused-until", "");
    let args = [&BANK_FILE_HERE[..], &PAST].concat();
    assert_eq!(untouched(&f, &args, IN_CLAUDE, 1), REFUSED_END);
}

/// [`bank_file`] whose item goes on until the time is up.
fn open_ended(shift: &str) -> String {
    format!("{}  - Ending: open-ended\n", bank_file(shift))
}

/// Open-ended work that nothing gives an end is refused in the preflight's words, while the plan
/// still waits. An end on the command, or the plan's own length, leaves only the offer to answer.
#[test]
fn a_waiting_plan_with_open_ended_work_and_no_end_is_refused_before_any_offer() {
    let f = waiting("fresh-refused-open-ended", "");
    let plan = "plans/bank-file/punch-list.md";
    for no_end in ["", "- Length: no limit"] {
        f.file(plan, &open_ended(no_end));
        assert_eq!(
            untouched(&f, &BANK_FILE_HERE, IN_CLAUDE, 1),
            [
                "refuse deadline an open-ended item has no clock, and a walkthrough with no clock \
                 never ends",
                "repair compose the shift through Hunt, which asks for hours; never invent a number",
                "refuse preflight the plan was not started and stays where it waits",
                "repair fix what the preflight named, then run this again",
            ],
            "{no_end}"
        );
    }
    f.file(plan, &open_ended("- Length: 5 hours"));
    assert_eq!(
        stopped(&f, &BANK_FILE_HERE, IN_CLAUDE),
        [ABOVE_150000, ANSWERS]
    );
    f.file(plan, &open_ended(""));
    for end in [["--hours", "5"], ["--until", "2099-01-01T00:00"]] {
        let args = [&BANK_FILE_HERE[..], &end].concat();
        assert_eq!(
            stopped(&f, &args, IN_CLAUDE),
            [ABOVE_150000, ANSWERS],
            "{end:?}"
        );
    }
}

/// The length its owner writes in the plan ends a shift that has not started, so once a start was
/// refused for want of an end, the length is what the next one needs, and the owner is asked. A
/// shift that was worked keeps the end it had, whatever its plan says, so it is still refused.
#[test]
fn a_length_added_to_the_plan_brings_the_offer_to_a_shift_that_was_refused_for_want_of_an_end() {
    let list = "shifts/bank-file/punch-list.md";
    let no_end =
        "refuse deadline an open-ended item has no clock, and a walkthrough with no clock \
                  never ends";
    let refused = |f: &Fixture, args: &[&str]| {
        let (said, code) = start_shift(f, args, IN_CLAUDE);
        assert_eq!(code, 1, "{said}");
        assert!(said.lines().any(|l| l == no_end), "{said}");
        assert_eq!(size_lines(&said), Vec::<&str>::new(), "{said}");
    };
    let f = waiting("fresh-refused-then-length", "");
    f.file("plans/bank-file/punch-list.md", &open_ended(""));
    refused(&f, &[&BANK_FILE_HERE[..], &["--no-offer"]].concat());
    refused(&f, &BANK_FILE_HERE);
    f.file(list, &open_ended("- Length: 5 hours"));
    let lines = stopped(&f, &BANK_FILE_HERE, IN_CLAUDE);
    assert_eq!(size_lines(&lines.join("\n")), [ABOVE_150000]);

    let f = paused("fresh-worked-then-length", &[]);
    f.file(list, &open_ended("- Length: 5 hours"));
    refused(&f, &BANK_FILE_HERE);
}

#[test]
fn a_paused_shift_given_an_end_that_has_passed_is_refused_before_any_offer() {
    let f = paused("fresh-paused-until", &[]);
    let args = [&BANK_FILE_HERE[..], &PAST].concat();
    assert_eq!(
        untouched(&f, &args, IN_CLAUDE, 1),
        [&["ok shift bank-file"], &REFUSED_END[..]].concat()
    );
}

/// The owner named the branch the shift works on, so it takes no other name. The one it is on is no
/// change, and leaves only the offer to answer.
#[test]
fn a_paused_shift_given_a_branch_it_cannot_take_is_refused_before_any_offer() {
    let f = paused("fresh-paused-branch", &["--branch", "bank/import"]);
    let on = |branch| [&BANK_FILE_HERE[..], &["--branch", branch]].concat();
    assert_eq!(
        untouched(&f, &on("bank/other"), IN_CLAUDE, 1),
        [
            "ok shift bank-file",
            "refuse branch this shift goes on on bank/import, not on bank/other: the owner named it \
             bank/import",
            "repair run this again without --branch",
        ]
    );
    let lines = stopped(&f, &on("bank/import"), IN_CLAUDE);
    assert_eq!(size_lines(&lines.join("\n")), [ABOVE_150000]);
}

/// A shift works with one member's settings, so it takes no other member's. Its own named again are
/// no change, and leave only the offer to answer.
#[test]
fn a_paused_shift_given_another_members_settings_is_refused_before_any_offer() {
    let f = waiting("fresh-paused-settings", "");
    f.file("settings/mina.json", "{}");
    f.file("settings/omar.json", "{}");
    start_and_pause(&f, &["--settings", "mina"]);
    let with = |member| [&BANK_FILE_HERE[..], &["--settings", member]].concat();
    assert_eq!(
        untouched(&f, &with("omar"), IN_CLAUDE, 1),
        [
            "ok shift bank-file",
            "refuse settings shift bank-file already uses settings/mina.json",
            "repair start it again without --settings, or file that shift with Archive first",
        ]
    );
    let lines = stopped(&f, &with("mina"), IN_CLAUDE);
    assert_eq!(size_lines(&lines.join("\n")), [ABOVE_150000]);
}

/// Open-ended work needs an end. A paused shift given none is refused, with no offer; given one
/// now, it is offered the fresh session, though the end is not kept before the owner answers.
#[test]
fn a_paused_shift_with_open_ended_work_is_offered_a_fresh_session_once_it_is_given_an_end() {
    let f = site_with(
        "fresh-start-open-ended",
        "- [ ] **1. Watch the bank feed.** <!-- id: aa11 -->\n  - Ending: open-ended\n",
        &[],
    );
    f.file("shifts/night/STOP", "");
    claude_settings(&f, GRANTED);
    claude_transcript(&f, &record("conversation", "claude-conversation.jsonl"));
    let night = ["--shift", "night", "--host", "claude"];
    let until = [&night[..], &["--hours", "5"]].concat();
    let lines = stopped(&f, &until, IN_CLAUDE);
    assert_eq!(size_lines(&lines.join("\n")), [ABOVE_150000]);

    let (said, code) = start_shift(&f, &night, IN_CLAUDE);
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("refuse deadline "), "{said}");
    assert_eq!(size_lines(&said), Vec::<&str>::new(), "{said}");

    // An end answers only for the end that was missing.
    f.file("rules.json", "{ \"watchMinutes\": 0,\n");
    let (said, code) = start_shift(&f, &until, IN_CLAUDE);
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("refuse rules "), "{said}");
    assert_eq!(size_lines(&said), Vec::<&str>::new(), "{said}");
}

/// The offer names the agent the plan's Main line chooses, in the preflight's own words.
#[test]
fn a_plan_whose_main_agent_is_on_the_conversations_host_is_offered_that_agent() {
    let main = "claude model claude-sonnet-5 effort low";
    let f = waiting("fresh-start-main", &format!("- Main: {main}"));
    let (_, preflights) = main_line("fresh-start-main-preflight", main, GRANTED);
    assert_eq!(
        stopped(&f, &BANK_FILE, IN_CLAUDE),
        [
            &format!("ok main {main}"),
            &preflights[0],
            ANSWERS_AS_CHOSEN,
        ]
    );
}

/// A Main agent on another host is offered no stay, so nothing says how to stay. The size is read
/// for the conversation's host all the same: Codex's own conversation holds 12500 tokens.
#[test]
fn a_plan_whose_main_agent_is_on_another_host_is_offered_no_stay() {
    let main = "codex model gpt-5.5 effort high";
    let f = waiting("fresh-start-main-codex", &format!("- Main: {main}"));
    codex_rollout(&f, &record("conversation", "codex-conversation.jsonl"));
    let (_, preflights) = main_line("fresh-start-main-codex-preflight", main, GRANTED);
    assert_eq!(
        stopped(
            &f,
            &BANK_FILE,
            &[IN_CLAUDE, &[("CODEX_THREAD_ID", THREAD)]].concat()
        ),
        [
            &format!("ok main {main}"),
            &preflights[0],
            "ok next the plan has not moved: run this again with --background",
        ]
    );
}

/// What the command names wins over the plan's Main line, and the offer says whose choice it is: a
/// model or an effort named alone is the command's too, so nothing says to pass none. The
/// conversation's own host alone leaves the model and the effort to the conversation. A model
/// named with no `--background` is said to be a background worker's before the offer of one.
#[test]
fn a_start_that_names_its_agent_over_the_main_line_is_offered_that_agent() {
    let for_a_worker = "warn worker --model, --effort and what follows -- are for a worker in the \
                        background, and this start has none: the conversation that works the shift \
                        keeps its own; add --background to start one with them";
    let above = "ok conversation-size 195478 tokens, above shift.freshSessionAboveTokens 150000: \
                 before anything else, ";
    let names = |agent: &str| {
        format!(
            "{above}offer to start the shift in a fresh session in the background on the agent \
             this command names, {agent}, or to stay in this conversation"
        )
    };
    let names_opus = names("claude model claude-opus-5-5");
    let names_effort = names("claude model claude-sonnet-5 effort high");
    let names_codex = format!(
        "{above}say that the agent this command names, codex, works on another host than this \
         conversation's, and start the shift in a fresh session in the background"
    );
    let elsewhere = "ok next the plan has not moved: run this again with --background";
    for (name, main, command, offer) in [
        (
            "fresh-start-names-model",
            "claude model claude-sonnet-5 effort low",
            &["--host", "claude", "--model", "claude-opus-5-5"][..],
            &[for_a_worker, &names_opus, ANSWERS_AS_CHOSEN][..],
        ),
        (
            "fresh-start-names-model-alone",
            "claude model claude-sonnet-5 effort low",
            &["--model", "claude-opus-5-5"],
            &[
                "ok main claude model claude-opus-5-5",
                for_a_worker,
                &names_opus,
                ANSWERS_AS_CHOSEN,
            ],
        ),
        (
            "fresh-start-names-effort-alone",
            "claude model claude-sonnet-5 effort low",
            &["--effort", "high"],
            &[
                "ok main claude model claude-sonnet-5 effort high",
                for_a_worker,
                &names_effort,
                ANSWERS_AS_CHOSEN,
            ],
        ),
        (
            "fresh-start-names-host",
            "claude model claude-sonnet-5 effort low",
            &["--host", "codex"],
            &[&names_codex, elsewhere],
        ),
        (
            "fresh-start-names-its-own",
            "codex model gpt-5.5 effort high",
            &["--host", "claude"],
            &[ABOVE_150000, ANSWERS],
        ),
    ] {
        let f = waiting(name, &format!("- Main: {main}"));
        let args = [&BANK_FILE[..], command].concat();
        assert_eq!(untouched(&f, &args, IN_CLAUDE, 3), offer, "{name}");
    }
}

/// The Main line's character works the shift whatever agent the command names, so the offer of that
/// agent names the character too.
#[test]
fn a_start_that_names_its_agent_is_offered_it_with_the_main_lines_character() {
    let offer = "ok conversation-size 195478 tokens, above shift.freshSessionAboveTokens 150000: \
                 before anything else, offer to start the shift in a fresh session in the \
                 background on the agent this command names, claude model claude-opus-5-5 as \
                 \"Mo\" (m0m0), or to stay in this conversation";
    for (name, command) in [
        (
            "fresh-start-character-model-alone",
            &["--model", "claude-opus-5-5"][..],
        ),
        (
            "fresh-start-character-host-and-model",
            &["--host", "claude", "--model", "claude-opus-5-5"],
        ),
    ] {
        let f = waiting(
            name,
            "- Main: claude model claude-sonnet-5 effort low as \"Mo\" (m0m0)",
        );
        keep_mo(&f);
        let said = untouched(&f, &[&BANK_FILE[..], command].concat(), IN_CLAUDE, 3);
        assert_eq!(size_lines(&said.join("\n")), [offer], "{name}");
    }
}

/// A shift that goes on with the agent that worked it, on another host: the offer says that this is
/// why, since neither the plan nor the command named one.
#[test]
fn a_paused_shift_that_was_worked_on_another_host_is_offered_no_stay() {
    let f = waiting("fresh-start-worked-elsewhere", "");
    let on_codex = [&BANK_FILE[..], &["--host", "codex", "--no-offer"]].concat();
    let (said, code) = start_shift(&f, &on_codex, IN_CLAUDE);
    assert_eq!(code, 0, "{said}");
    f.file(
        "shifts/bank-file/runtime/.shift-session",
        &format!("{THREAD}\n\n\n\ncodex\n"),
    );
    f.file("shifts/bank-file/STOP", "");
    assert_eq!(
        stopped(&f, &["--shift", "bank-file"], IN_CLAUDE),
        [
            "ok shift bank-file",
            "ok conversation-size 195478 tokens, above shift.freshSessionAboveTokens 150000: \
             before anything else, say that the agent that worked this shift, codex, works on \
             another host than this conversation's, and start the shift in a fresh session in the \
             background - pass start-shift no --host, --model or --effort, so the shift goes on \
             with the agent that worked it",
            "ok next the shift was not started: run this again with --background",
        ]
    );
}

/// The same conversation, where Start has named the shift.
const BANK_FILE_IN_CLAUDE: &[(&str, &str)] = &[
    ("NIGHTSHIFT_HOST", "claude"),
    ("CLAUDE_CODE_SESSION_ID", SESSION),
    ("NIGHTSHIFT_SHIFT", "bank-file"),
];

/// The plan Bank file, whose Shift section says `shift`, worked in the background on claude-sonnet-5
/// at low effort and paused, beside the Claude Code conversation that holds 195478 tokens.
#[cfg(unix)]
fn worked_on_sonnet(name: &str, shift: &str) -> Fixture {
    let f = ready_for_the_background(name);
    with_a_waiting_plan(&f, shift);
    let on_sonnet = ["--model", "claude-sonnet-5", "--effort", "low"];
    let (said, code) = start_in_the_background(&f, &[&BANK_FILE_HERE[..], &on_sonnet[..]].concat());
    assert_eq!(code, 0, "{said}");
    let result = f
        .project
        .join(".nightshift/shifts/bank-file/runtime/worker-result");
    let deadline = Instant::now() + Duration::from_secs(40);
    while !fs::read_to_string(&result).is_ok_and(|t| t.contains("exit=")) {
        assert!(Instant::now() < deadline, "the worker never ended");
        std::thread::sleep(Duration::from_millis(100));
    }
    fs::remove_file(home(&f).join("worker-args")).expect("its command line goes");
    f.file("shifts/bank-file/STOP", "");
    f
}

/// A paused shift goes on with the model and the effort it was worked on, which are not the
/// conversation's, whether its plan names nobody or a host alone. `start-shift` offers them, the
/// preflight offers them in the same words, and the yes that passes none starts the worker on them.
#[cfg(unix)]
#[test]
fn a_paused_shift_is_offered_the_model_and_effort_it_was_worked_on() {
    for (name, main, whose, chooses) in [
        (
            "fresh-start-worked-on",
            "",
            "the agent that worked this shift",
            "the shift goes on with the agent that worked it",
        ),
        (
            "fresh-start-worked-on-host",
            "- Main: claude",
            "the plan's Main agent",
            "the plan's Main line chooses the agent",
        ),
    ] {
        let f = worked_on_sonnet(name, main);
        let offer = format!(
            "ok conversation-size 195478 tokens, above shift.freshSessionAboveTokens 150000: \
             before anything else, offer to start the shift in a fresh session in the background \
             on {whose}, claude model claude-sonnet-5 effort low, or to stay in this conversation \
             - pass start-shift no --host, --model or --effort, so {chooses}"
        );
        let shift = ["--shift", "bank-file"];
        let lines = stopped(&f, &shift, IN_CLAUDE);
        assert_eq!(
            lines[lines.len() - 2..],
            [
                &offer,
                "ok next the shift was not started: run this again with --background for the \
                 fresh session, or with --no-offer to stay",
            ],
            "{name}: {lines:?}"
        );
        let (said, code) = preflight(&f, "claude", BANK_FILE_IN_CLAUDE);
        assert_eq!(
            (size_lines(&said), code),
            (vec![offer.as_str()], 0),
            "{said}"
        );
        let (said, code) = start_in_the_background(&f, &shift);
        assert_eq!(code, 0, "{said}");
        let args = worker_args(&f);
        assert!(
            args.contains("--model\nclaude-sonnet-5\n") && args.contains("--effort\nlow\n"),
            "{name}: {args}"
        );
    }
}

/// A Main line that cannot be read chooses no agent, and `start-shift` refuses to choose one itself:
/// the preflight offers the conversation's own model and effort, which Start passes with its host.
#[cfg(unix)]
#[test]
fn a_paused_shift_whose_main_line_cannot_be_read_is_offered_the_conversations_model() {
    let f = worked_on_sonnet("fresh-start-main-misread", "");
    f.file(
        "shifts/bank-file/punch-list.md",
        &bank_file("- Main: claude model"),
    );
    let (said, code) = start_shift(&f, &["--shift", "bank-file"], IN_CLAUDE);
    assert!(code == 1 && said.contains("refuse plan Main"), "{said}");
    let (said, code) = preflight(&f, "claude", BANK_FILE_IN_CLAUDE);
    assert_eq!((size_lines(&said), code), (vec![ABOVE_150000], 0), "{said}");
}

/// A worker that would stop at its first prompt is not offered: the owner starts the plan in a new
/// chat, or stays, unless the agent works on another host.
#[test]
fn a_plan_whose_worker_would_ask_first_is_offered_a_new_chat() {
    let asks = r#"{"theme":"dark"}"#;
    let f = waiting("fresh-start-asks-first", "");
    claude_settings(&f, asks);
    let settings = home(&f).join(".claude/settings.json");
    assert_eq!(
        stopped(&f, &BANK_FILE_HERE, IN_CLAUDE),
        [
            &format!(
                "ok conversation-size 195478 tokens, above shift.freshSessionAboveTokens 150000: \
                 before anything else, offer to start the shift in a new chat instead of the \
                 background, since a worker in the background would stop at its first prompt ({} \
                 grants no headless permissions), or to stay in this conversation",
                settings.display()
            ),
            "ok next the plan has not moved: the owner starts it in the new chat, or run this \
             again with --no-offer to stay",
        ]
    );

    let main = "claude model claude-sonnet-5 effort low";
    let f = waiting("fresh-start-elsewhere-asks", &format!("- Main: {main}"));
    claude_settings(&f, asks);
    codex_conversation(&f, None);
    let in_codex = [("NIGHTSHIFT_HOST", "codex"), ("CODEX_THREAD_ID", THREAD)];
    let settings = home(&f).join(".claude/settings.json");
    assert_eq!(
        stopped(&f, &BANK_FILE, &in_codex),
        [
            &format!("ok main {main}"),
            &format!(
                "ok conversation-size 200000 tokens, above shift.freshSessionAboveTokens 150000: \
                 before anything else, say that the plan's Main agent, {main}, works on another \
                 host than this conversation's, and offer to start the shift in a new chat on \
                 that host instead of the background, since a worker in the background would stop \
                 at its first prompt ({} grants no headless permissions)",
                settings.display()
            ),
            "ok next the plan has not moved: the owner starts it in the new chat",
        ]
    );
}

/// What the conversation's record does not name, the owner is asked for, and the start is run again
/// with the answer.
#[test]
fn a_start_whose_conversation_names_no_model_or_effort_takes_them_from_the_owner() {
    let turn = |more: &str| {
        format!(
            r#"{{"timestamp":"2026-12-20T09:00:01.000Z","type":"turn_context","payload":{{"cwd":"/w/bank-import","approval_policy":"on-request",{more}"summary":"auto"}}}}"#
        )
    };
    let in_codex = [("NIGHTSHIFT_HOST", "codex"), ("CODEX_THREAD_ID", THREAD)];
    for (name, more, adds) in [
        (
            "fresh-start-no-effort",
            r#""model":"gpt-5.5","#,
            "--background --model gpt-5.5 and the --effort the owner names",
        ),
        (
            "fresh-start-no-model",
            r#""effort":"high","#,
            "--background --effort high and the --model the owner names",
        ),
        (
            "fresh-start-neither",
            "",
            "--background and the --model and --effort the owner names",
        ),
    ] {
        let f = waiting(name, "");
        codex_conversation(&f, Some(&turn(more)));
        let args = [&BANK_FILE[..], &["--host", "codex"]].concat();
        let lines = stopped(&f, &args, &in_codex);
        assert_eq!(
            lines.last().map(String::as_str),
            Some(
                format!(
                    "ok next the plan has not moved: run this again with {adds} for the fresh \
                     session, or with --no-offer to stay"
                )
                .as_str()
            ),
            "{name}"
        );
    }
}

/// Puts on record that the conversation `session` on `host` works the shift `shift`, as the guard on
/// its first shell call does, and that the shift was armed.
fn worked_in(f: &Fixture, shift: &str, host: &str, session: &str) {
    f.file(
        &format!("shifts/{shift}/runtime/.shift-session"),
        &format!("{session}\n\n\n\n{host}\n"),
    );
    f.file(
        &format!("shifts/{shift}/runtime/usage/marks.tsv"),
        "1797000000\tarm\t\t\t\n",
    );
}

/// What the morning page of the shift `shift` says, under Time and tokens, of the conversation it
/// was started in.
fn started_with(f: &Fixture, shift: &str) -> Vec<String> {
    time_and_tokens(f, shift)
        .into_iter()
        .filter(|l| l.contains("Started with"))
        .collect()
}

/// The lines of the morning page of the shift `shift` under Time and tokens, in their order.
fn time_and_tokens(f: &Fixture, shift: &str) -> Vec<String> {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ns"));
    command
        .args(["morning-receipt", "--project"])
        .arg(&f.project)
        .current_dir(&f.project)
        .env("HOME", home(f))
        .env("NIGHTSHIFT_SHIFT", shift);
    let (page, err, code) = execute(command, None);
    assert_eq!(code, 0, "{err}");
    let (_, section) = page
        .split_once("\n## Time and tokens\n")
        .expect("the section is on the page");
    section
        .lines()
        .take_while(|l| !l.starts_with("## "))
        .map(str::to_owned)
        .collect()
}

const STARTED_WITH: &str = "- Started with: 195.5k tokens already in the conversation";

/// The owner stays: the morning page says what the conversation already held when the shift was
/// started in it, by the record of the host it is on.
#[test]
fn the_morning_page_says_how_big_the_conversation_was_when_the_owner_stays_in_it() {
    let in_codex = [("NIGHTSHIFT_HOST", "codex"), ("CODEX_THREAD_ID", THREAD)];
    for (name, host, named, session, line) in [
        (
            "fresh-morning-claude",
            "claude",
            IN_CLAUDE,
            SESSION,
            STARTED_WITH,
        ),
        (
            "fresh-morning-codex",
            "codex",
            &in_codex[..],
            THREAD,
            "- Started with: 200.0k tokens already in the conversation",
        ),
    ] {
        let f = waiting(name, "");
        codex_conversation(&f, None);
        let stay = [&BANK_FILE[..], &["--host", host, "--no-offer"]].concat();
        let (said, code) = start_shift(&f, &stay, named);
        assert_eq!(code, 0, "{said}");
        worked_in(&f, "bank-file", host, session);
        assert_eq!(started_with(&f, "bank-file"), [line], "{name}");
    }
}

/// The page says it for a conversation the owner was offered nothing in too, since a shift there
/// begins with those tokens all the same.
#[test]
fn the_morning_page_says_how_big_a_conversation_within_the_threshold_was() {
    let f = site(
        "fresh-morning-within",
        &[("freshSessionAboveTokens", 300_000.into())],
    );
    claude_transcript(&f, &record("conversation", "claude-conversation.jsonl"));
    let night = ["--shift", "night", "--host", "claude"];
    let (said, code) = start_shift(&f, &night, IN_CLAUDE);
    assert_eq!(code, 0, "{said}");
    worked_in(&f, "night", "claude", SESSION);
    assert_eq!(started_with(&f, "night"), [STARTED_WITH]);
}

/// The size sits with the times, after them and before the token table, as the page's doc says.
#[test]
fn the_morning_page_says_how_big_the_conversation_was_before_its_token_table() {
    let f = site("fresh-morning-order", &[]);
    claude_transcript(&f, &record("conversation", "claude-conversation.jsonl"));
    let night = ["--shift", "night", "--host", "claude", "--no-offer"];
    let (said, code) = start_shift(&f, &night, IN_CLAUDE);
    assert_eq!(code, 0, "{said}");
    worked_in(&f, "night", "claude", SESSION);
    let section = time_and_tokens(&f, "night");
    let at = section
        .iter()
        .position(|l| l == STARTED_WITH)
        .unwrap_or_else(|| panic!("{section:?}"));
    assert!(at > 0 && section[at - 1].starts_with("- "), "{section:?}");
    assert_eq!(
        section[at..=at + 2],
        [STARTED_WITH, "", "| Tokens | Amount |"],
        "{section:?}"
    );
}

/// A preflight that only asks and a start that stops for the owner leave nothing for the page; the
/// preflight that starts the shift does.
#[test]
fn a_preflight_that_only_asks_leaves_no_size_for_the_morning_page() {
    let f = site("fresh-morning-asked", &[]);
    claude_settings(&f, GRANTED);
    claude_transcript(&f, &record("conversation", "claude-conversation.jsonl"));
    let night = ["--shift", "night", "--host", "claude"];
    stopped(&f, &night, IN_CLAUDE);
    worked_in(&f, "night", "claude", SESSION);
    assert_eq!(started_with(&f, "night"), Vec::<String>::new());

    let (said, code) = preflight(&f, "claude", IN_CLAUDE);
    assert_eq!(code, 0, "{said}");
    worked_in(&f, "night", "claude", SESSION);
    assert_eq!(started_with(&f, "night"), [STARTED_WITH]);
}

/// A finished shift's files stay as they are, so a preflight that finds nothing left to work leaves
/// its page alone; and with no shift there is no page to keep a size for.
#[test]
fn a_preflight_with_no_shift_to_start_keeps_no_size() {
    let f = site_with(
        "fresh-morning-finished",
        "- [x] **1. Import the bank file.** <!-- id: aa11 -->\n",
        &[],
    );
    claude_transcript(&f, &record("conversation", "claude-conversation.jsonl"));
    f.file("shifts/night/STOP", "");
    worked_in(&f, "night", "claude", SESSION);
    f.file(
        "shifts/night/runtime/usage/conversation-at-start",
        &format!("90000\t{SESSION}\n"),
    );
    let (said, code) = preflight(&f, "claude", IN_CLAUDE);
    assert!(code == 0 && said.contains("ok markers kept\n"), "{said}");
    assert_eq!(size_lines(&said).len(), 1, "{said}");
    assert_eq!(
        started_with(&f, "night"),
        ["- Started with: 90.0k tokens already in the conversation"]
    );

    let f = site("fresh-morning-no-shift", &[]);
    claude_transcript(&f, &record("conversation", "claude-conversation.jsonl"));
    fs::remove_dir_all(f.project.join(".nightshift/shifts/night")).expect("the shift goes");
    let (said, code) = preflight(&f, "claude", IN_CLAUDE);
    assert_eq!(code, 0, "{said}");
    assert_eq!(size_lines(&said).len(), 1, "{said}");
    let sizes: Vec<String> = kept(&f)
        .into_iter()
        .filter(|path| path.contains("conversation-at-start"))
        .collect();
    assert_eq!(sizes, Vec::<String>::new());
}

/// A worker in the background starts fresh, so the size of the conversation that started it is not
/// on its page.
#[cfg(unix)]
#[test]
fn the_morning_page_of_a_shift_worked_in_the_background_says_nothing_of_the_conversation() {
    let f = ready_for_the_background("fresh-morning-background");
    claude_transcript(&f, &record("conversation", "claude-conversation.jsonl"));
    let yes = ["--shift", "night", "--host", "claude", "--background"];
    let (said, code) = start_shift(&f, &yes, IN_CLAUDE);
    assert_eq!(code, 0, "{said}");
    let args = worker_args(&f);
    let worker = args
        .split_once("--session-id\n")
        .and_then(|(_, rest)| rest.lines().next())
        .expect("the worker's own session");
    worked_in(&f, "night", "claude", worker);
    assert_eq!(started_with(&f, "night"), Vec::<String>::new());
}

/// The size is a token figure, so a page whose tokens the owner turned off leaves it out.
#[test]
fn a_morning_page_without_tokens_leaves_the_conversations_size_out() {
    let f = site("fresh-morning-off", &[]);
    let path = f.project.join(".nightshift/rules.json");
    let mut rules: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&path).expect("the rules")).expect("their JSON");
    rules["receipts"]["usage"] = "off".into();
    f.file("rules.json", &format!("{rules:#}\n"));
    claude_settings(&f, GRANTED);
    claude_transcript(&f, &record("conversation", "claude-conversation.jsonl"));
    let (said, code) = preflight(&f, "claude", IN_CLAUDE);
    assert_eq!(code, 0, "{said}");
    worked_in(&f, "night", "claude", SESSION);
    assert_eq!(started_with(&f, "night"), Vec::<String>::new());
}
