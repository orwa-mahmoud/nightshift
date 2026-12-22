//! `ns start-preflight` says how big the conversation Start runs in has grown, by its host's own
//! record of it, beside `shift.freshSessionAboveTokens`: above it, Start offers a fresh session
//! before anything else. A host whose record gives no reading gets no line, and the line never
//! changes whether the shift may arm. A yes parks each need an open item's elevation is denied
//! for, then starts the worker on the agent the offer named, told to load the nightshift skill and
//! to run `projects add` and the bind phase first.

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

/// The size lines among what the preflight printed.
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
    let mut command = Command::new(env!("CARGO_BIN_EXE_ns"));
    command
        .args(["start-shift", "--plan", "Bank import", "--project"])
        .arg(&f.project)
        .current_dir(&f.project)
        .env("HOME", home(f))
        .env("XDG_CONFIG_HOME", home(f).join(".config"))
        .env_remove("NIGHTSHIFT_SHIFT")
        .env_remove("CLAUDE_PROJECT_DIR")
        .env_remove("CODEX_PROJECT_DIR")
        .env_remove("CLAUDE_CONFIG_DIR")
        .env_remove("CODEX_HOME");
    let (out, err, code) = execute(command, None);
    assert_eq!(code, 0, "{out}{err}");
    out.lines()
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
    let mut command = Command::new(env!("CARGO_BIN_EXE_ns"));
    command
        .arg("start-shift")
        .args(args)
        .args(["--background", "--project"])
        .arg(&f.project)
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
        .env_remove("CODEX_HOME");
    let (out, err, code) = execute(command, None);
    (format!("{out}{err}"), code)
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
