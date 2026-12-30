//! `ns start-preflight` says how big the conversation Start runs in has grown, by its host's own
//! record of it, beside `shift.freshSessionAboveTokens`: above it, Start offers a fresh session
//! before anything else, once an item is open to start. A host whose record gives no reading gets
//! no line, and the line never changes whether the shift may arm. A yes parks each need an open
//! item's elevation is denied for, then starts the worker on the agent the offer named, told to load
//! the nightshift skill and to run `projects add` and the bind phase first. `ns start-shift` without
//! `--background` stops with the same offer before the shift moves or changes, unless it is told to
//! make none.
//! When the owner stays, the morning page says how big the conversation was.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
#[cfg(unix)]
use std::time::{Duration, Instant};

use crate::support::{execute, fake_program, fixture_path, plugin_root, system_path, Fixture};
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

/// The line the same conversation gets when nothing is open to start.
const NOTHING_OPEN: &str =
    "ok conversation-size 195478 tokens, above shift.freshSessionAboveTokens 150000; nothing is \
    open to start here, so no fresh session is offered yet: once the owner chooses the work, ns \
    start-shift offers it";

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
    crate::support::read_record(&path).unwrap_or_else(|e| panic!("{} reads: {e}", path.display()))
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
    f.file("state-version", "5\n");
    f.file(
        "shifts/night/punch-list.md",
        &format!("# Punch List — Bank import\n\n## Items\n\n{items}"),
    );
    let mut rules: serde_json::Value = serde_json::from_str(TEMPLATE).expect("the template");
    for (key, value) in shift {
        rules["shift"][*key] = value.clone();
    }
    f.file("rules.json", &format!("{rules:#}\n"));
    crate::support::write_record(f.project.join(".gitignore"), ".nightshift/\n")
        .expect("an ignore");
    git(&f.project, &["init", "-q", "-b", "main"]);
    git(&f.project, &["add", ".gitignore"]);
    git(&f.project, &["commit", "-q", "-m", "start"]);
    install_agents(&f);
    f
}

/// Lets a worker of Claude Code and of Codex be started from the home of `f`: each program on the
/// `PATH`, and for Codex, which loads no plugin for one session, the copy of Nightshift it has.
fn install_agents(f: &Fixture) {
    let bin = home(f).join("bin");
    let copy = home(f).join(".codex/plugins/cache/here/nightshift/1.0.0");
    for folder in [&bin, &copy.join("runtime"), &copy.join("bin")] {
        fs::create_dir_all(folder).expect("a folder");
    }
    for program in ["claude", "codex"] {
        fake_program(&bin, program, &[]);
    }
    let core = format!("bin/ns{}", std::env::consts::EXE_SUFFIX);
    for (file, text) in [
        ("runtime/ns", ""),
        ("runtime/core-locations", "bin/ns\n"),
        (&core, ""),
    ] {
        crate::support::write_record(copy.join(file), text).expect("a file of the copy");
    }
    let enabled = "[plugins.\"nightshift@here\"]\nenabled = true\n";
    crate::support::write_record(home(f).join(".codex/config.toml"), enabled)
        .expect("Codex's settings");
}

/// Takes the CLI `program` off the `PATH` of `f`.
fn uninstall(f: &Fixture, program: &str) {
    let suffix = if cfg!(windows) { ".cmd" } else { "" };
    fs::remove_file(home(f).join(format!("bin/{program}{suffix}"))).expect("the CLI goes");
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
    crate::support::write_record(path, text).expect("the transcript");
}

/// Keep `text` as the owner's Claude Code settings, which a worker in the background reads too.
fn claude_settings(f: &Fixture, text: &str) {
    let path = home(f).join(".claude/settings.json");
    fs::create_dir_all(path.parent().expect("a folder")).expect("the settings folder");
    crate::support::write_record(path, text).expect("the settings");
}

/// The file [`claude_settings`] writes, as [`execute`] gives a path the core prints.
fn shown_claude_settings(f: &Fixture) -> String {
    fixture_path(&home(f).join(".claude/settings.json"))
}

/// Settings that let a worker in the background run its commands without asking first.
const GRANTED: &str = r#"{"permissions":{"defaultMode":"bypassPermissions"}}"#;

/// Keep `text` as the Codex rollout of `THREAD`, where the host keeps it under the home.
fn codex_rollout(f: &Fixture, text: &str) {
    let path = home(f).join(format!(
        ".codex/sessions/2026/12/20/rollout-2026-12-20T09-00-00-{THREAD}.jsonl"
    ));
    fs::create_dir_all(path.parent().expect("a folder")).expect("the day folder");
    crate::support::write_record(path, text).expect("the rollout");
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
        .env("PATH", system_path(&home(f).join("bin")))
        .env("NIGHTSHIFT_PLUGIN_ROOT", plugin_root())
        .env_remove("NIGHTSHIFT_SHIFT")
        .env_remove("CLAUDE_PROJECT_DIR")
        .env_remove("CODEX_PROJECT_DIR")
        .env_remove("CLAUDE_CONFIG_DIR")
        .env_remove("CODEX_HOME")
        .env_remove("CLAUDE_CODE_SESSION_ID")
        .env_remove("CODEX_THREAD_ID")
        .env_remove("CODEX_SANDBOX")
        .env_remove("CODEX_SANDBOX_NETWORK_DISABLED")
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
        .env("PATH", system_path(&home(f).join("bin")))
        .env("NS_BIN", env!("CARGO_BIN_EXE_ns"))
        .env("NIGHTSHIFT_PLUGIN_ROOT", plugin_root())
        .env("NIGHTSHIFT_WORKER_SETTLE_SECONDS", "1")
        .env_remove("NIGHTSHIFT_SHIFT")
        .env_remove("CLAUDE_PROJECT_DIR")
        .env_remove("CODEX_PROJECT_DIR")
        .env_remove("CLAUDE_CONFIG_DIR")
        .env_remove("CODEX_HOME")
        .env_remove("CODEX_SANDBOX")
        .env_remove("CODEX_SANDBOX_NETWORK_DISABLED")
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
    let settings = shown_claude_settings(&f);
    let (said, code) = preflight(&f, "claude", &[("CLAUDE_CODE_SESSION_ID", SESSION)]);
    assert_eq!(code, 0, "{said}");
    assert_eq!(
        size_lines(&said),
        [format!(
            "ok conversation-size 195478 tokens, above shift.freshSessionAboveTokens 150000: \
            before anything else, offer to start the shift in a new chat instead of the \
            background, since a worker in the background would stop at its first prompt \
            ({settings} grants no headless permissions), or to stay in this conversation"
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
    let f = main_shift(
        "fresh-main-claude-elsewhere",
        "claude model claude-sonnet-5 effort low",
    );
    claude_settings(&f, GRANTED);
    codex_conversation(&f, None);
    assert_eq!(
        main_chosen(&f),
        "ok main claude model claude-sonnet-5 effort low",
        "start-shift given none of the conversation's choices"
    );
    let (said, code) = preflight(&f, "codex", &[("CODEX_THREAD_ID", THREAD)]);
    assert_eq!(code, 0, "{said}");
    assert_eq!(
        size_lines(&said),
        [
            "ok conversation-size 200000 tokens, above shift.freshSessionAboveTokens 150000: \
          before anything else, say that the plan's Main agent, claude model claude-sonnet-5 \
          effort low, works on another host than this conversation's, and start the shift in a \
          fresh session in the background - pass start-shift no --host, --model or --effort, so \
          the plan's Main line chooses the agent"
        ],
        "{said}"
    );
}

/// Nightshift passes a Codex worker no approval flag, so Codex's own settings decide whether it
/// asks before a command, and at the shipped launch scope no sandbox flag, so they also decide what
/// it may write: a Main agent on Codex gets a new chat there, whatever the Claude Code settings
/// say, and still no stay.
#[test]
fn an_offer_for_a_shift_whose_main_agent_is_on_codex_is_a_new_chat_there() {
    let (f, lines) = main_line(
        "fresh-main-codex",
        "codex model gpt-5.5 effort high",
        GRANTED,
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
          works on another host than this conversation's, and offer to start the shift in a new \
          chat on that host instead of the background, since a worker in the background may stop \
          at its first prompt (Nightshift starts Codex's worker with no approval flag, so Codex's \
          own settings decide whether it asks, and at the shipped launch scope no sandbox flag, so \
          they also decide what it may write)"
        ]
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
            shown_claude_settings(&f)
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
        serde_json::from_str(&crate::support::read_record(&path).expect("the rules"))
            .expect("their JSON");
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
printf '%s' \"$CLAUDE_CONFIG_DIR\" > \"$HOME/worker-settings\"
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
    crate::support::read_record(kept).expect("the command line")
}

/// The prompt the stand-in worker was given, whole once it has kept its command line after it.
#[cfg(unix)]
fn worker_prompt(f: &Fixture) -> String {
    worker_args(f);
    crate::support::read_record(home(f).join("worker-prompt")).expect("the prompt")
}

/// A site where a start in the background can run: a stand-in Claude Code that keeps its command
/// line, settings that let it work without asking, and no watchman.
#[cfg(unix)]
fn ready_for_the_background(name: &str) -> Fixture {
    let f = site(name, &[]);
    let path = f.project.join(".nightshift/rules.json");
    let mut rules: serde_json::Value =
        serde_json::from_str(&crate::support::read_record(&path).expect("the rules"))
            .expect("their JSON");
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

/// A shift whose plan names an account works in that account's own settings folder, where the agent
/// signed in to it, and one that names none in the person's usual one.
#[cfg(unix)]
#[test]
fn a_shift_works_in_the_settings_folder_of_the_account_its_plan_names() {
    for (seat, account) in [("claude/work", true), ("claude", false)] {
        let f = ready_for_the_background(&format!("account-{account}"));
        let own = home(&f).join(".config/nightshift");
        let folder = own.join("accounts/claude/work");
        fs::create_dir_all(&folder).expect("the account's folder");
        for (file, text) in [
            (folder.join("settings.json"), GRANTED),
            (
                own.join("agents.json"),
                r#"{"version":1,"hosts":{"claude":{"connections":{"work":{"account":true,"label":"Work"}}}}}"#,
            ),
        ] {
            crate::support::write_record(file, text).expect("a file of the person's");
        }
        f.file(
            "plans/bank-file/punch-list.md",
            &format!("# Punch List — Bank file\n\n## Shift\n\n- Main: {seat}\n\n## Items\n\n- [ ] **1. Import the bank file.** <!-- id: bb22 -->\n"),
        );
        let (said, code) = start_in_the_background(&f, &["--plan", "bank-file"]);
        assert_eq!(code, 0, "{said}");
        worker_args(&f);
        let given =
            crate::support::read_record(home(&f).join("worker-settings")).expect("the folder");
        let wanted = if account {
            folder.display().to_string()
        } else {
            String::new()
        };
        assert_eq!(given, wanted, "{said}");
    }
}

/// The character Mo, who prefers no seat, kept in the app of the person `f` belongs to.
fn keep_mo(f: &Fixture) {
    let app = home(f).join(".config/nightshift/app");
    fs::create_dir_all(&app).expect("the app folder");
    let mo = serde_json::json!({
        "id": "m0m0", "createdAt": "2026-12-13T08:00:00.000Z", "name": "Mo",
        "instructions": "Mo keeps the plan in view.", "skills": [], "preferredSeats": [],
    });
    nightshift_application::system::app_store::AppStore::open(&app)
        .and_then(|store| {
            store.put(
                nightshift_application::system::app_store::Records::Characters,
                "m0m0",
                &mo.to_string(),
            )
        })
        .expect("Mo is kept");
}

/// A Main line that names only a character who prefers no seat chooses no agent: the offer is the
/// conversation's own model and effort with nothing said of what to pass, and the yes that passes
/// them, as Start's skill says, starts the worker on them.
#[cfg(unix)]
#[test]
fn a_main_line_naming_only_a_character_is_started_on_the_agent_the_offer_named() {
    let f = ready_for_the_background("fresh-yes-character");
    claude_transcript(&f, &record("conversation", "claude-conversation.jsonl"));
    keep_mo(&f);
    f.file(
        "shifts/night/punch-list.md",
        "# Punch List — Bank import\n\n## Shift\n\n- Main: as \"Mo\" (m0m0)\n\n## Items\n\n\
         - [ ] **1. Import the bank file.** <!-- id: aa11 -->\n",
    );
    let (said, code) = preflight(&f, "claude", &[("CLAUDE_CODE_SESSION_ID", SESSION)]);
    assert_eq!(code, 0, "{said}");
    assert_eq!(size_lines(&said), [ABOVE_150000], "{said}");
    let yes = [
        "--shift",
        "night",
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
        serde_json::from_str(&crate::support::read_record(&path).expect("the rules"))
            .expect("their JSON");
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
            let text =
                crate::support::read_record(file.expect("a decision").path()).expect("its text");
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
    let log = crate::support::read_record(found.join("runtime/shift-log.md"))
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
    while nightshift_application::system::process::pid_alive(pid)
        == nightshift_application::system::process::Alive::Yes
    {
        assert!(Instant::now() < deadline, "the worker never ended");
        std::thread::sleep(Duration::from_millis(100));
    }
    crate::agents_gone::stand_in(&f, &home(&f).join("bin/claude"), FAILING_CLAUDE);
    let woke = wake_the_watchman(&f);
    let orders = crate::support::read_record(home(&f).join("orders")).unwrap_or_default();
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

/// What the preflight says in `f` of rules whose threshold is written as `written`, in a Claude
/// Code conversation that holds 195478 tokens, and its exit status.
fn with_threshold_written(name: &str, written: &str) -> (Vec<String>, i32) {
    let f = site(name, &[("freshSessionAboveTokens", 424_242.into())]);
    let path = f.project.join(".nightshift/rules.json");
    let rules = crate::support::read_record(&path).expect("the rules");
    let placed = "\"freshSessionAboveTokens\": 424242";
    assert!(rules.contains(placed), "{rules}");
    let rules = rules.replace(placed, &format!("\"freshSessionAboveTokens\": {written}"));
    crate::support::write_record(&path, rules).expect("the rules are written");
    claude_settings(&f, GRANTED);
    claude_transcript(&f, &record("conversation", "claude-conversation.jsonl"));
    let (said, code) = preflight(&f, "claude", &[("CLAUDE_CODE_SESSION_ID", SESSION)]);
    let lines = said
        .lines()
        .filter(|l| l.starts_with("refuse rules") || l.starts_with("ok conversation-size"))
        .map(str::to_owned)
        .collect();
    (lines, code)
}

/// A threshold Start cannot read as a count of tokens refuses the rules, as an item budget it cannot
/// read does, and names the value as written. Values the reader refuses already still refuse, and a
/// count, in a string too, is read.
#[test]
fn a_threshold_start_cannot_read_refuses_the_rules_and_names_the_value() {
    for written in ["\"many\"", "\"\"", "null", "true", "18446744073709551616"] {
        assert_eq!(
            with_threshold_written("fresh-unread-threshold", written),
            (
                vec![format!(
                    "refuse rules rules.json is not the accepted shape: \
                     shift.freshSessionAboveTokens is {written}, not a number of tokens from 0 to \
                     18446744073709551615"
                )],
                1
            ),
            "{written}"
        );
    }
    for written in ["1.5", "1e5", "-1"] {
        let (lines, code) = with_threshold_written("fresh-refused-threshold", written);
        assert!(
            code == 1
                && lines.len() == 1
                && lines[0].starts_with("refuse rules rules.json is not the accepted shape: "),
            "{written}: {lines:?}"
        );
    }
    for (written, read) in [
        ("\"300000\"", "300000"),
        ("18446744073709551615", "18446744073709551615"),
    ] {
        assert_eq!(
            with_threshold_written("fresh-read-threshold", written),
            (
                vec![format!(
                    "ok conversation-size 195478 tokens, within shift.freshSessionAboveTokens {read}"
                )],
                0
            ),
            "{written}"
        );
    }
}

/// What the preflight counts in `f` and says of the conversation, in a Claude Code one that holds
/// 195478 tokens and whose worker would run without asking first.
fn counted_and_said(f: &Fixture) -> Vec<String> {
    claude_settings(f, GRANTED);
    claude_transcript(f, &record("conversation", "claude-conversation.jsonl"));
    let (said, code) = preflight(f, "claude", IN_CLAUDE);
    assert_eq!(code, 0, "{said}");
    let counted = ["ok punch-list ", "ok staged ", "ok conversation-size "];
    said.lines()
        .filter(|l| counted.iter().any(|topic| l.starts_with(topic)))
        .map(str::to_owned)
        .collect()
}

const NOTHING_STAGED: &str = "ok staged orders=0 drafts=0 plans=0";

/// A fresh session is offered to start open work in: a shift whose every item is done has none.
#[test]
fn a_finished_shift_gets_no_offer_yet() {
    let f = site_with(
        "fresh-open-finished",
        "- [x] **1. Import the bank file.** <!-- id: aa11 -->\n",
        &[],
    );
    f.file("shifts/night/STOP", "");
    assert_eq!(
        counted_and_said(&f),
        [
            "ok punch-list open=0 ticked=1",
            NOTHING_STAGED,
            NOTHING_OPEN
        ]
    );
}

#[test]
fn a_project_with_no_shift_gets_no_offer_yet() {
    let f = site("fresh-open-no-shift", &[]);
    fs::remove_dir_all(f.project.join(".nightshift/shifts/night")).expect("the shift goes");
    assert_eq!(
        counted_and_said(&f),
        [
            "ok punch-list open=0 ticked=0",
            NOTHING_STAGED,
            NOTHING_OPEN
        ]
    );
}

/// The owner has not chosen the plan yet: `ns start-shift` makes its offer when they do.
#[test]
fn a_waiting_plan_alone_gets_no_offer_before_the_owner_chooses_it() {
    let f = waiting("fresh-open-plan", "");
    fs::remove_dir_all(f.project.join(".nightshift/shifts/night")).expect("the shift goes");
    assert_eq!(
        counted_and_said(&f),
        [
            "ok punch-list open=0 ticked=0",
            "ok staged orders=0 drafts=0 plans=1",
            NOTHING_OPEN
        ]
    );
}

/// An item stopped at its budget is open again only when its owner says so.
#[test]
fn a_shift_whose_items_are_all_stopped_at_their_budget_gets_no_offer_yet() {
    let f = site_with(
        "fresh-open-stopped",
        "- [-] **1. Import the bank file.** <!-- id: aa11 -->\n\
         - [-] **2. Match the payments.** <!-- id: cc33 -->\n",
        &[],
    );
    assert_eq!(
        counted_and_said(&f),
        [
            "ok punch-list open=0 ticked=0 stopped=2",
            NOTHING_STAGED,
            NOTHING_OPEN
        ]
    );
}

#[test]
fn a_shift_with_one_open_item_left_gets_the_offer() {
    let f = site_with(
        "fresh-open-one",
        "- [x] **1. Import the bank file.** <!-- id: aa11 -->\n\
         - [-] **2. Match the payments.** <!-- id: cc33 -->\n\
         - [ ] **3. Write the report.** <!-- id: dd44 -->\n",
        &[],
    );
    assert_eq!(
        counted_and_said(&f),
        [
            "ok punch-list open=1 ticked=1 stopped=1",
            NOTHING_STAGED,
            ABOVE_150000
        ]
    );
}

/// With nothing open, a conversation that would be offered nothing anyway is told why as ever.
#[test]
fn a_conversation_within_the_threshold_is_told_so_when_nothing_is_open_too() {
    for (name, above, said) in [
        (
            "fresh-open-within",
            300_000,
            "ok conversation-size 195478 tokens, within shift.freshSessionAboveTokens 300000",
        ),
        (
            "fresh-open-zero",
            0,
            "ok conversation-size 195478 tokens; shift.freshSessionAboveTokens is 0, so no fresh \
             session is offered",
        ),
    ] {
        let f = site_with(
            name,
            "- [x] **1. Import the bank file.** <!-- id: aa11 -->\n",
            &[("freshSessionAboveTokens", above.into())],
        );
        assert_eq!(
            counted_and_said(&f),
            ["ok punch-list open=0 ticked=1", NOTHING_STAGED, said]
        );
    }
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

/// Nightshift passes a Codex worker no approval flag, so Codex's own settings decide whether it
/// asks before a command, and at the shipped launch scope no sandbox flag, so they also decide what
/// it may write, and nobody in the background can answer: a Codex conversation is offered a new
/// chat, with the conversation's model and effort left to that chat.
#[test]
fn a_codex_conversation_is_offered_a_new_chat_instead_of_the_background() {
    let turn = r#"{"timestamp":"2026-12-20T09:00:01.000Z","type":"turn_context","payload":{"cwd":"/w/bank-import","approval_policy":"on-request","model":"gpt-5.5","effort":"high","summary":"auto"}}"#;
    assert_eq!(
        codex_offer("fresh-codex-new-chat", Some(turn)),
        [
            "ok conversation-size 200000 tokens, above shift.freshSessionAboveTokens 150000: \
          before anything else, offer to start the shift in a new chat instead of the \
          background, since a worker in the background may stop at its first prompt (Nightshift \
          starts Codex's worker with no approval flag, so Codex's own settings decide whether it \
          asks, and at the shipped launch scope no sandbox flag, so they also decide what it may \
          write), or to stay in this conversation"
        ]
    );
}

/// The watch agent a start's member settings or a waiting plan's own rules name is started in place
/// of Codex's own worker, so a Codex conversation is offered the background, on the model and effort
/// of its own last turn.
#[test]
fn a_codex_conversation_whose_start_names_a_watch_agent_is_offered_the_background() {
    let turn = r#"{"timestamp":"2026-12-20T09:00:01.000Z","type":"turn_context","payload":{"cwd":"/w/bank-import","approval_policy":"on-request","model":"gpt-5.5","effort":"high","summary":"auto"}}"#;
    let in_codex = [("NIGHTSHIFT_HOST", "codex"), ("CODEX_THREAD_ID", THREAD)];
    let own_program = r#"{"watchAgent":"bank-agent"}"#;
    for (name, member, plans_own) in [
        ("member", own_program, ""),
        ("plans-own", "{}", own_program),
    ] {
        let f = waiting_with_minas(&format!("fresh-codex-watch-{name}"), "", member);
        if !plans_own.is_empty() {
            f.file("plans/bank-file/rules.json", plans_own);
        }
        codex_conversation(&f, Some(turn));
        fake_program(&home(&f).join("bin"), "bank-agent", &[]);
        let args = [&BANK_FILE[..], &["--host", "codex", "--settings", "mina"]].concat();
        assert_eq!(
            stopped(&f, &args, &in_codex),
            [
                "ok conversation-size 200000 tokens, above shift.freshSessionAboveTokens 150000: \
                 before anything else, offer to start the shift in a fresh session in the \
                 background on model gpt-5.5 at effort high, or to stay in this conversation",
                "ok next the plan has not moved: run this again with --background --model gpt-5.5 \
                 --effort high for the fresh session, or with --no-offer to stay",
            ],
            "{name}"
        );
    }
}

/// A worker started by a command inside Codex's sandbox is held in it too, where it cannot work. So
/// the owner's own watch agent, offered in the background outside the sandbox, is a new chat there.
#[test]
fn a_watch_agent_is_offered_as_a_new_chat_from_inside_the_codex_sandbox() {
    let f = waiting_with_minas(
        "fresh-codex-watch-penned",
        "",
        r#"{"watchAgent":"bank-agent"}"#,
    );
    codex_conversation(&f, None);
    fake_program(&home(&f).join("bin"), "bank-agent", &[]);
    let args = [&BANK_FILE[..], &["--host", "codex", "--settings", "mina"]].concat();
    assert_eq!(
        stopped(&f, &args, IN_CODEXS_SANDBOX),
        [
            "ok conversation-size 200000 tokens, above shift.freshSessionAboveTokens 150000: \
             before anything else, offer to start the shift in a new chat instead of the \
             background, since no worker can be started from inside the Codex sandbox, or to stay \
             in this conversation",
            "ok next the plan has not moved: the owner starts it in the new chat, or run this \
             again with --no-offer to stay",
        ]
    );
}

/// The size lines of a Claude Code conversation whose one call, `call`, read 200000 tokens, when
/// its worker would run without asking first.
fn claude_offer(name: &str, call: &str) -> Vec<String> {
    let f = site(name, &[]);
    claude_settings(&f, GRANTED);
    claude_transcript(&f, call);
    let (said, code) = preflight(&f, "claude", &[("CLAUDE_CODE_SESSION_ID", SESSION)]);
    assert_eq!(code, 0, "{said}");
    size_lines(&said).into_iter().map(str::to_owned).collect()
}

/// A call that read 200000 tokens, on claude-opus-5-5 at high effort.
const CLAUDE_CALL: &str = r#"{"isSidechain":false,"message":{"model":"claude-opus-5-5","role":"assistant","content":[{"type":"text","text":"The plan is ready."}],"usage":{"input_tokens":3,"cache_creation_input_tokens":1200,"cache_read_input_tokens":198797,"output_tokens":400}},"requestId":"req_01","type":"assistant","effort":"high"}"#;

/// The offer names what the record gives and says to ask the owner for the rest.
#[test]
fn an_offer_whose_record_names_no_effort_says_to_ask_the_owner_for_it() {
    let call = CLAUDE_CALL.replace(r#","effort":"high""#, "");
    assert_eq!(
        claude_offer("fresh-claude-no-effort", &call),
        [
            "ok conversation-size 200000 tokens, above shift.freshSessionAboveTokens 150000: \
          before anything else, offer to start the shift in a fresh session in the background on \
          model claude-opus-5-5, or to stay in this conversation - ask the owner for the effort, \
          which the conversation's record does not name"
        ]
    );
}

#[test]
fn an_offer_whose_record_names_no_model_says_to_ask_the_owner_for_it() {
    let call = CLAUDE_CALL.replace(r#""model":"claude-opus-5-5","#, "");
    assert_eq!(
        claude_offer("fresh-claude-no-model", &call),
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
    let call = CLAUDE_CALL
        .replace(r#""model":"claude-opus-5-5","#, "")
        .replace(r#","effort":"high""#, "");
    assert_eq!(
        claude_offer("fresh-claude-no-model-or-effort", &call),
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

/// A command of the Codex conversation `THREAD` that Codex's sandbox holds.
const IN_CODEXS_SANDBOX: &[(&str, &str)] = &[
    ("NIGHTSHIFT_HOST", "codex"),
    ("CODEX_THREAD_ID", THREAD),
    ("CODEX_SANDBOX", "seatbelt"),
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
        let text = crate::support::read_record(path).unwrap_or_else(|_| "{}".to_owned());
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

/// The rules a waiting plan keeps beside it become its shift's own once Start moves it, so they
/// decide its threshold before the move too, over the member settings the start names.
#[test]
fn a_waiting_plans_own_rules_decide_its_threshold_before_it_moves() {
    let f = waiting("fresh-start-plan-threshold", "");
    let threshold =
        |tokens: u64| format!("{{\"shift\":{{\"freshSessionAboveTokens\":{tokens}}}}}\n");
    let with_mina = [&BANK_FILE_HERE[..], &["--settings", "mina"]].concat();
    f.file("settings/mina.json", &threshold(300_000));
    f.file("plans/bank-file/rules.json", &threshold(160_000));
    let lines = stopped(&f, &with_mina, IN_CLAUDE);
    assert_eq!(
        size_lines(&lines.join("\n")),
        [ABOVE_150000.replace("150000", "160000")],
        "the plan's own over the member's"
    );
    f.file("settings/mina.json", &threshold(160_000));
    f.file("plans/bank-file/rules.json", &threshold(300_000));
    let (said, code) = start_shift(&f, &with_mina, IN_CLAUDE);
    assert_eq!(
        (size_lines(&said), code),
        (Vec::<&str>::new(), 0),
        "the plan's own above the size: {said}"
    );
}

/// A profile the team's rules choose lays its permissions over theirs, so a category it denies is
/// parked before a start in the background as one the rules deny is.
#[cfg(unix)]
#[test]
fn a_fresh_session_in_the_background_parks_a_need_the_teams_profile_denies() {
    let f = ready_for_the_background("fresh-yes-profile-needs");
    f.file(
        "catalogs/profiles/night.md",
        "# Night — the team's unattended nights\n\nPlan item: recommended\n\
         Plan contract: recommended\nReceipt: item\nMorning report: recommended\n\
         Containers: deny\n\n## When to use\n\nNights nobody watches the shift.\n",
    );
    let path = f.project.join(".nightshift/rules.json");
    let mut rules: serde_json::Value =
        serde_json::from_str(&crate::support::read_record(&path).expect("the rules"))
            .expect("their JSON");
    rules["plan"]["profile"] = "night".into();
    f.file("rules.json", &format!("{rules:#}\n"));
    f.file(
        "shifts/night/punch-list.md",
        "# Punch List — Bank import\n\n## Items\n\n\
         - [ ] **1. Import the bank file.** <!-- id: aa11 -->\n\
         - [ ] **2. Start the bank's test database.** <!-- id: bb22 -->\n  - Run `docker compose up -d`.\n",
    );
    let (said, code) = start_in_the_background(&f, &["--shift", "night", "--host", "claude"]);
    assert_eq!(code, 0, "{said}");
    let parked = format!("ok parked containers: {DATABASE}");
    assert!(said.lines().any(|l| l == parked), "{parked} in {said}");
}

/// The launch scope a waiting plan's own rules name is its worker's once Start moves it, so the
/// background is offered only when that scope can start one.
#[test]
fn a_waiting_plans_own_launch_scope_decides_whether_the_background_is_offered() {
    let f = waiting("fresh-start-plan-scope", "");
    f.file("plans/bank-file/rules.json", STARTS_NONE);
    assert_eq!(
        stopped(&f, &BANK_FILE_HERE, IN_CLAUDE),
        [
            new_chat_since(NO_SCOPE),
            "ok next the plan has not moved: the owner starts it in the new chat, or run this \
             again with --no-offer to stay"
                .to_owned(),
        ]
    );
}

/// A length a waiting plan keeps in its own rules ends its open-ended work, as a length its text
/// says does, so the owner is asked rather than refused.
#[test]
fn a_length_in_a_waiting_plans_own_rules_brings_the_offer_to_open_ended_work() {
    let f = waiting("fresh-start-plan-length", "");
    f.file("plans/bank-file/punch-list.md", &open_ended(""));
    f.file("plans/bank-file/rules.json", "{\"shift\":{\"hours\":5}}\n");
    let lines = stopped(&f, &BANK_FILE_HERE, IN_CLAUDE);
    assert_eq!(size_lines(&lines.join("\n")), [ABOVE_150000]);
}

/// A waiting plan's own rules that are not JSON may name the plan's characters, so the start refuses
/// them before any offer, and the plan stays where it waits.
#[test]
fn a_waiting_plans_own_rules_that_are_not_json_are_refused_before_any_offer() {
    let f = waiting("fresh-start-plan-rules-unread", "");
    f.file("plans/bank-file/rules.json", "{ not json\n");
    let said = untouched(&f, &BANK_FILE_HERE, IN_CLAUDE, 1);
    let [refused, repair] = &said[..] else {
        panic!("{said:?}");
    };
    assert!(
        refused.starts_with("refuse character ")
            && refused.ends_with(
                "/.nightshift/plans/bank-file/rules.json is not JSON: key must be a string at \
                 line 1 column 3"
            ),
        "{refused}"
    );
    assert_eq!(repair, "repair fix what it names, then run this again");
    assert_eq!(goes_on(&f, &BANK_FILE_HERE), (false, refusal(&said)));
}

/// A waiting plan's own rules that the strict read refuses, as for a pattern that is not a valid
/// extended regular expression, are left out of the offer: the team's threshold stands, so a
/// conversation under it is offered nothing, and once the plan moves, Start refuses the file, as it
/// does when asked to stay.
#[test]
fn a_waiting_plans_own_rules_the_strict_read_refuses_leave_the_offer_as_without_them() {
    let (mut said_by_start, mut refused_by_start) = (Vec::new(), Vec::new());
    for flags in [&[][..], &["--no-offer"]] {
        let f = site(
            &format!("fresh-start-plan-rules-refused{}", flags.join("")),
            &[("freshSessionAboveTokens", 300_000.into())],
        );
        with_a_waiting_plan(&f, "");
        f.file(
            "plans/bank-file/rules.json",
            r#"{"elevation":{"wide":{"pattern":"("}}}"#,
        );
        let (said, code) = start_shift(&f, &[&BANK_FILE_HERE[..], flags].concat(), IN_CLAUDE);
        let lines: Vec<String> = said
            .lines()
            .filter(|l| l.starts_with("ok conversation-size ") || l.starts_with("refuse "))
            // The refusal names the shift's rules by their place in the state folder, and `execute`
            // reads with `/` only a path that starts at a drive.
            .map(|l| fixture_path(Path::new(l)))
            .collect();
        said_by_start.push((flags, lines, code));
        let refused = vec![
            "refuse rules rules.json is not the accepted shape: shifts/bank-file/rules.json: \
             elevation.wide.pattern is not a valid extended regular expression"
                .to_owned(),
            "refuse preflight the shift was not started".to_owned(),
        ];
        refused_by_start.push((flags, refused, 1));
    }
    assert_eq!(said_by_start, refused_by_start);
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
            "refuse plan the plan bank-file has no open item",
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

/// A paused shift whose worktree is on record works there again, so its worker reads the settings
/// that worktree holds, not only what is committed there: with the grant only in the worktree's
/// uncommitted settings, Start offers the background.
#[test]
fn a_paused_shift_whose_worktree_is_on_record_reads_the_grant_held_there() {
    let f = paused("fresh-paused-worktree-grant", &[]);
    claude_settings(&f, r#"{"theme":"dark"}"#);
    let listed = Command::new("git")
        .args(["worktree", "list", "--porcelain"])
        .current_dir(&f.project)
        .output()
        .expect("git runs");
    let listed = String::from_utf8_lossy(&listed.stdout).into_owned();
    let worktrees: Vec<&str> = listed
        .lines()
        .filter_map(|l| l.strip_prefix("worktree "))
        .filter(|w| w.contains("/.nightshift/worktrees/"))
        .collect();
    assert_eq!(worktrees.len(), 1, "the shift's worktree: {listed}");
    let settings = Path::new(worktrees[0]).join(".claude");
    fs::create_dir_all(&settings).expect("the worktree's Claude Code folder");
    crate::support::write_record(settings.join("settings.local.json"), GRANTED)
        .expect("a grant in the worktree");
    assert_eq!(
        stopped(&f, &BANK_FILE_HERE, IN_CLAUDE),
        [
            "ok shift bank-file",
            ABOVE_150000,
            "ok next the shift was not started: run this again with --background --model \
             claude-opus-5-5 --effort high for the fresh session, or with --no-offer to stay",
        ]
    );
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
    fs::remove_file(
        without_list
            .project
            .join(".nightshift/shifts/bank-file/contract.md"),
    )
    .expect("the list goes");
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

/// The plan Bank file with open-ended work, its Shift section saying `shift`, started in the
/// conversation with `more` on the command, and paused.
fn paused_open_ended(name: &str, shift: &str, more: &[&str]) -> Fixture {
    let f = waiting(name, "");
    f.file("plans/bank-file/punch-list.md", &open_ended(shift));
    start_and_pause(&f, more);
    f
}

/// The first moment of 2026, long past, as the clock in the tests' zone says it.
const LONG_AGO: (i64, &str) = (1_767_225_600, "2026-01-01 04:00 (UTC+04:00)");

/// The first moment of 2100, still to come.
const TO_COME: i64 = 4_102_444_800;

/// The shift in `folder` keeps the end `file` in its deadline file, and `policy` as its policy's.
fn ends(f: &Fixture, folder: &str, file: i64, policy: serde_json::Value) {
    f.file(&format!("{folder}/runtime/deadline"), &format!("{file}\n"));
    let path = f
        .project
        .join(".nightshift")
        .join(folder)
        .join("runtime/shift-policy.json");
    let mut doc: serde_json::Value =
        serde_json::from_str(&crate::support::read_record(&path).expect("the policy"))
            .expect("its JSON");
    doc["deadlineEpoch"] = policy;
    crate::support::write_record(&path, format!("{doc:#}\n")).expect("the policy is written");
}

/// The shift in `folder` was worked: its readings hold the mark of its arming.
fn was_worked(f: &Fixture, folder: &str) {
    f.file(
        &format!("{folder}/runtime/usage/marks.tsv"),
        "1797000000\tarm\t\t\t\n",
    );
}

/// The time the shift in `folder` was given is over, in both places that keep it.
fn end_passed(f: &Fixture, folder: &str) {
    let (at, _) = LONG_AGO;
    ends(f, folder, at, at.into());
}

/// What the preflight says of open-ended work whose end passed `LONG_AGO`, once the start goes on,
/// and how the worked shift `name` takes a new length; then the refusal `refused`.
fn out_of_time(name: Option<&str>, refused: [&str; 2]) -> Vec<String> {
    let (_, spoken) = LONG_AGO;
    let mut lines = vec![
        format!(
            "warn passed-deadline it passed at {spoken}, so the shift goes on without one; its \
             owner gives it a new one with ns start-shift --shift NAME --hours N, or --until TIME"
        ),
        "explain passed-deadline A paused shift whose deadline has passed goes on without one, and \
         does not get a silent new budget. Do not ask for hours and do not invent a time budget: \
         only the owner names a new length."
            .to_owned(),
        "refuse deadline an open-ended item has no clock, and a walkthrough with no clock never \
         ends"
            .to_owned(),
        "repair compose the shift through Hunt, which asks for hours; never invent a number"
            .to_owned(),
    ];
    lines.extend(name.map(|name| {
        format!(
            "repair a shift that goes on takes a new length from its owner: ns start-shift --shift \
             {name} --hours N"
        )
    }));
    lines.extend(refused.map(str::to_owned));
    lines
}

/// The lines of `said` that refuse a start, or tell of an end that has passed.
fn refusal(said: &[String]) -> Vec<String> {
    let told = [
        "refuse ",
        "repair ",
        "warn passed-deadline ",
        "explain passed-deadline ",
    ];
    said.iter()
        .filter(|line| told.iter().any(|t| line.starts_with(t)))
        .cloned()
        .collect()
}

/// The start `args` with no offer, so the preflight runs on the shift as it goes on: whether it
/// went on, and what it said of its refusal when it did not.
fn goes_on(f: &Fixture, args: &[&str]) -> (bool, Vec<String>) {
    let stay = [args, &["--no-offer"]].concat();
    let (said, code) = start_shift(f, &stay, IN_CLAUDE);
    assert!(code == 0 || code == 1, "{said}");
    let lines: Vec<String> = said.lines().map(str::to_owned).collect();
    match code {
        0 => (true, vec![]),
        _ => (false, refusal(&lines)),
    }
}

/// Open-ended work whose end has passed goes on with none once the start goes on, and the preflight
/// refuses it, whichever way the owner answers. So the start says so before the offer, in the
/// preflight's words, and leaves the shift as it is, paused. An end it is given now, or a list whose
/// last item ends it, leaves only the offer to answer.
#[test]
fn a_paused_shift_whose_open_ended_work_is_out_of_time_is_refused_before_any_offer() {
    let by_shift = ["--shift", "bank-file", "--host", "claude"];
    for (name, shift, more, worked) in [
        ("hours", "", &["--hours", "5"][..], true),
        ("length", "- Length: 5 hours", &[], false),
    ] {
        let refused = out_of_time(
            worked.then_some("bank-file"),
            [
                "refuse preflight the shift was not started",
                "repair fix what the preflight named, then run this again",
            ],
        );
        for (by, args) in [("plan", &BANK_FILE_HERE[..]), ("shift", &by_shift)] {
            let f = paused_open_ended(&format!("fresh-out-of-time-{name}-{by}"), shift, more);
            end_passed(&f, "shifts/bank-file");
            if worked {
                was_worked(&f, "shifts/bank-file");
            }
            let given = [args, &["--hours", "3"]].concat();
            let lines = stopped(&f, &given, IN_CLAUDE);
            assert_eq!(size_lines(&lines.join("\n")), [ABOVE_150000], "{name} {by}");
            let said = untouched(&f, args, IN_CLAUDE, 1);
            assert_eq!(
                said,
                [&["ok shift bank-file".to_owned()][..], &refused].concat(),
                "{name} {by}"
            );
            assert_eq!(goes_on(&f, args), (false, refusal(&said)), "{name} {by}");
        }
    }
    let f = paused("fresh-out-of-time-finite", &["--hours", "5"]);
    end_passed(&f, "shifts/bank-file");
    let lines = stopped(&f, &BANK_FILE_HERE, IN_CLAUDE);
    assert_eq!(size_lines(&lines.join("\n")), [ABOVE_150000]);
    assert_eq!(goes_on(&f, &BANK_FILE_HERE), (true, vec![]));
}

/// The preflight takes a passed end out of each place it is kept and goes on with what is left, so
/// an end still to come in either place leaves only the offer to answer.
#[test]
fn a_paused_shift_with_an_end_still_to_come_in_one_place_is_offered_a_fresh_session() {
    let (passed, _) = LONG_AGO;
    for (name, file, policy) in [
        ("file", TO_COME, serde_json::Value::Null),
        ("policy", passed, TO_COME.into()),
    ] {
        let f = paused_open_ended(&format!("fresh-end-in-the-{name}"), "", &["--hours", "5"]);
        ends(&f, "shifts/bank-file", file, policy);
        let lines = stopped(&f, &BANK_FILE_HERE, IN_CLAUDE);
        assert_eq!(size_lines(&lines.join("\n")), [ABOVE_150000], "{name}");
        assert_eq!(goes_on(&f, &BANK_FILE_HERE), (true, vec![]), "{name}");
    }
}

/// A shift started in this conversation that never armed, and was not stopped, is not picked up
/// where it was left: its start keeps the end its policy holds, even one that has passed, and goes on,
/// so it is offered the fresh session. With no end in its policy and its file's passed, it has none,
/// and is refused as the preflight refuses it: with no word of the passed end, and with its readings
/// set aside, no new length.
#[test]
fn a_shift_that_never_armed_keeps_the_end_its_policy_holds_and_is_offered_a_fresh_session() {
    let (passed, _) = LONG_AGO;
    let never_armed = |name: &str, policy: serde_json::Value| {
        let f = waiting(name, "");
        f.file("plans/bank-file/punch-list.md", &open_ended(""));
        let stay = [&BANK_FILE_HERE[..], &["--no-offer", "--hours", "5"]].concat();
        let (said, code) = start_shift(&f, &stay, IN_CLAUDE);
        assert_eq!(code, 0, "{said}");
        ends(&f, "shifts/bank-file", passed, policy);
        f
    };
    let f = never_armed("fresh-never-armed-policy", passed.into());
    let lines = stopped(&f, &BANK_FILE_HERE, IN_CLAUDE);
    assert_eq!(size_lines(&lines.join("\n")), [ABOVE_150000]);
    assert_eq!(goes_on(&f, &BANK_FILE_HERE), (true, vec![]));

    let f = never_armed("fresh-never-armed-file", serde_json::Value::Null);
    was_worked(&f, "shifts/bank-file");
    let refused = out_of_time(
        None,
        [
            "refuse preflight the shift was not started",
            "repair fix what the preflight named, then run this again",
        ],
    );
    let said = untouched(&f, &BANK_FILE_HERE, IN_CLAUDE, 1);
    assert_eq!(
        said,
        [&["ok shift bank-file".to_owned()][..], &refused[2..]].concat()
    );
    assert_eq!(goes_on(&f, &BANK_FILE_HERE), (false, refusal(&said)));
}

/// A shift moved back among the plans by hand keeps the end it was given in its folder, and the
/// start that moves it again keeps it: while it is to come the plan is offered the fresh session, and
/// once it has passed the plan is refused, in the words of the preflight that refuses it after the
/// move, but for the last, which says the plan did not move.
#[test]
fn a_waiting_plan_that_keeps_an_end_of_its_own_is_offered_a_fresh_session_while_it_is_to_come() {
    let f = paused_open_ended("fresh-waiting-own-end", "", &["--hours", "5"]);
    was_worked(&f, "shifts/bank-file");
    let state = f.project.join(".nightshift");
    fs::rename(
        state.join("shifts/bank-file"),
        state.join("plans/bank-file"),
    )
    .expect("moved back");
    assert_eq!(
        stopped(&f, &BANK_FILE_HERE, IN_CLAUDE),
        [ABOVE_150000, ANSWERS]
    );
    end_passed(&f, "plans/bank-file");
    let said = untouched(&f, &BANK_FILE_HERE, IN_CLAUDE, 1);
    assert_eq!(
        said,
        out_of_time(
            Some("bank-file"),
            [
                "refuse preflight the plan was not started and stays where it waits",
                "repair fix what the preflight named, then run this again",
            ]
        )
    );
    let (went_on, preflight) = goes_on(&f, &BANK_FILE_HERE);
    let told = said.len() - 2;
    assert_eq!((went_on, &preflight[..told]), (false, &said[..told]));
}

/// A shift's list with open items whose title line is gone names no plan, and the shift goes on all
/// the same, so the owner is offered the fresh session first.
#[test]
fn a_paused_shift_whose_list_names_no_plan_is_offered_a_fresh_session() {
    let f = paused("fresh-paused-untitled-list", &[]);
    let list = f.project.join(".nightshift/shifts/bank-file/punch-list.md");
    let text = crate::support::read_record(&list).expect("the shift's list");
    let (_, untitled) = text.split_once('\n').expect("a title line");
    assert!(
        untitled.contains("- [ ] **1. Import the bank file.**"),
        "{untitled}"
    );
    crate::support::write_record(&list, untitled).expect("the list is written");
    let said = stopped(&f, &BANK_FILE_HERE, IN_CLAUDE);
    assert_eq!(size_lines(&said.join("\n")), [ABOVE_150000]);
    assert_eq!(goes_on(&f, &BANK_FILE_HERE), (true, vec![]));
}

/// The shift's own list, moved to another folder with a link left in its place.
fn list_linked_elsewhere(f: &Fixture) -> [PathBuf; 2] {
    let list = f.project.join(".nightshift/shifts/bank-file/contract.md");
    let elsewhere = f.project.join("bank-file-list.md");
    fs::rename(&list, &elsewhere).expect("the list moves");
    crate::support::symlink(&elsewhere, &list);
    [list, elsewhere]
}

/// A shift's list that is a link to a file kept elsewhere is not the shift's own, so the start
/// refuses it once it goes on, whichever way the owner answers. The start says so before the offer,
/// in the same words, and leaves the shift as it is.
#[test]
fn a_paused_shift_whose_list_is_a_link_is_refused_before_any_offer() {
    let f = paused("fresh-paused-linked-list", &[]);
    list_linked_elsewhere(&f);
    let by_shift = ["--shift", "bank-file", "--host", "claude"];
    let said = untouched(&f, &by_shift, IN_CLAUDE, 1);
    assert_eq!(
        said,
        [
            "ok shift bank-file",
            "refuse shift bank-file already holds another punch list",
            "repair pick another plan name, or file that shift with Archive first",
        ]
    );
    assert_eq!(goes_on(&f, &by_shift), (false, refusal(&said)));
}

/// A shift's list that cannot be opened is refused as one that cannot be read, not as another
/// plan's, before the offer as once the start goes on.
#[test]
fn a_paused_shift_whose_list_cannot_be_opened_is_refused_before_any_offer() {
    let f = paused("fresh-paused-unopened-list", &[]);
    let list = f.project.join(".nightshift/shifts/bank-file/contract.md");
    fs::remove_file(&list).expect("the list goes");
    fs::create_dir(&list).expect("a folder in its place");
    let why = fs::read(&list).expect_err("a folder is no file");
    let by_shift = ["--shift", "bank-file", "--host", "claude"];
    let said = untouched(&f, &by_shift, IN_CLAUDE, 1);
    assert_eq!(
        said,
        [
            "ok shift bank-file",
            &format!(
                "refuse punch-list .nightshift/shifts/bank-file/contract.md cannot be read: {why}"
            ),
            "repair make the file readable again, and write no new list in its place",
        ]
    );
    assert_eq!(goes_on(&f, &by_shift), (false, refusal(&said)));
}

/// With several things wrong, a paused shift is refused for the one the start meets first once it
/// goes on: the branch, then the member's settings, then its list, then an end given now that has
/// passed, then open-ended work out of time. Each put right in turn brings the next.
#[test]
fn a_paused_shift_with_several_things_wrong_is_refused_for_the_first_the_start_meets() {
    let f = waiting("fresh-paused-order", "");
    f.file("plans/bank-file/punch-list.md", &open_ended(""));
    f.file("settings/mina.json", "{}");
    f.file("settings/omar.json", "{}");
    start_and_pause(
        &f,
        &[
            "--branch",
            "bank/import",
            "--settings",
            "mina",
            "--hours",
            "5",
        ],
    );
    end_passed(&f, "shifts/bank-file");
    let [list, elsewhere] = list_linked_elsewhere(&f);

    let refused = |more: &[&str]| {
        let args = [&["--shift", "bank-file", "--host", "claude"][..], more].concat();
        let said = untouched(&f, &args, IN_CLAUDE, 1);
        assert_eq!(said.first().map(String::as_str), Some("ok shift bank-file"));
        said[1..].to_vec()
    };
    let (branch, settings, end) = (["--branch", "bank/other"], ["--settings", "omar"], PAST);
    assert_eq!(
        refused(&[&branch[..], &settings, &end].concat()),
        [
            "refuse branch this shift goes on on bank/import, not on bank/other: the owner named it \
             bank/import",
            "repair run this again and name no branch (--branch)",
        ]
    );
    assert_eq!(
        refused(&[&settings[..], &end].concat()),
        [
            "refuse settings the shift bank-file already uses settings/mina.json",
            "repair choose no settings (--settings), or file that shift with Archive first",
        ]
    );
    assert_eq!(
        refused(&end),
        [
            "refuse shift bank-file already holds another punch list",
            "repair pick another plan name, or file that shift with Archive first",
        ]
    );
    fs::remove_file(&list).expect("the link goes");
    fs::rename(&elsewhere, &list).expect("the list is back");
    assert_eq!(refused(&end), REFUSED_END);
    assert_eq!(
        refused(&[]),
        out_of_time(
            None,
            [
                "refuse preflight the shift was not started",
                "repair fix what the preflight named, then run this again",
            ]
        )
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
            "repair run this again and name no branch (--branch)",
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
            "refuse settings the shift bank-file already uses settings/mina.json",
            "repair choose no settings (--settings), or file that shift with Archive first",
        ]
    );
    let lines = stopped(&f, &with("mina"), IN_CLAUDE);
    assert_eq!(size_lines(&lines.join("\n")), [ABOVE_150000]);
}

/// A shift keeps the settings it started with. A member's settings named when it goes on are laid over
/// them, and every other setting stays as it was.
#[test]
fn a_paused_shift_that_goes_on_with_a_members_settings_takes_them_and_keeps_the_rest() {
    nightshift_application::connect(nightshift_infra::adapters());
    let f = waiting("fresh-paused-member", "");
    f.file("settings/mina.json", "{ \"watchMinutes\": 7 }");
    start_and_pause(&f, &[]);
    let value = |name: &str| {
        let site = nightshift_application::project::site::Site::open(
            &f.project,
            Some("bank-file".to_owned()),
        )
        .expect("the shift opens");
        let held = nightshift_application::rules::freeze::read(&site).expect("its settings");
        let one = held.settings.iter().find(|setting| setting.name == name);
        one.map(|setting| setting.value.clone()).expect("a setting")
    };
    let receipts = value("receipts.enabled");
    assert_ne!(value("watchMinutes"), serde_json::json!(7));
    f.file("rules.json", "{ \"receipts\": { \"enabled\": false } }");
    start_and_pause(&f, &["--settings", "mina"]);
    assert_eq!(value("watchMinutes"), serde_json::json!(7));
    assert_eq!(value("receipts.enabled"), receipts);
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
            "ok next the plan has not moved: the owner starts it in the new chat",
        ]
    );
}

/// A Main agent on another host whose worker runs without asking first: the yes starts it in the
/// background, and nothing says how to stay.
#[test]
fn a_plan_whose_main_agent_on_another_host_runs_unasked_is_offered_the_background_there() {
    let main = "claude model claude-sonnet-5 effort low";
    let f = waiting("fresh-start-main-claude", &format!("- Main: {main}"));
    codex_conversation(&f, None);
    let in_codex = [("NIGHTSHIFT_HOST", "codex"), ("CODEX_THREAD_ID", THREAD)];
    assert_eq!(
        stopped(&f, &BANK_FILE, &in_codex),
        [
            &format!("ok main {main}"),
            "ok conversation-size 200000 tokens, above shift.freshSessionAboveTokens 150000: \
             before anything else, say that the plan's Main agent, claude model claude-sonnet-5 \
             effort low, works on another host than this conversation's, and start the shift in a \
             fresh session in the background - pass start-shift no --host, --model or --effort, so \
             the plan's Main line chooses the agent",
            "ok next the plan has not moved: run this again with --background",
        ]
    );
}

/// A Main agent on another host is no worker the Codex sandbox lets start either: from inside it, the
/// offer is a new chat on that host, still with no stay.
#[test]
fn a_main_agent_on_another_host_is_offered_as_a_new_chat_from_inside_the_codex_sandbox() {
    let main = "claude model claude-sonnet-5 effort low";
    let f = waiting("fresh-start-main-penned", &format!("- Main: {main}"));
    codex_conversation(&f, None);
    assert_eq!(
        stopped(&f, &BANK_FILE, IN_CODEXS_SANDBOX),
        [
            &format!("ok main {main}"),
            "ok conversation-size 200000 tokens, above shift.freshSessionAboveTokens 150000: \
             before anything else, say that the plan's Main agent, claude model claude-sonnet-5 \
             effort low, works on another host than this conversation's, and offer to start the \
             shift in a new chat on that host instead of the background, since no worker can be \
             started from inside the Codex sandbox",
            NEW_CHAT_THERE,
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
         conversation's, and offer to start the shift in a new chat on that host instead of the \
         background, since a worker in the background may stop at its first prompt (Nightshift \
         starts Codex's worker with no approval flag, so Codex's own settings decide whether it \
         asks, and at the shipped launch scope no sandbox flag, so they also decide what it may \
         write)"
    );
    let elsewhere = "ok next the plan has not moved: the owner starts it in the new chat";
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

/// The plan Bank file, worked on Codex and paused, beside the Claude Code conversation that holds
/// 195478 tokens.
fn worked_on_codex(name: &str) -> Fixture {
    let f = waiting(name, "");
    let on_codex = [&BANK_FILE[..], &["--host", "codex", "--no-offer"]].concat();
    let (said, code) = start_shift(&f, &on_codex, IN_CLAUDE);
    assert_eq!(code, 0, "{said}");
    f.file(
        "shifts/bank-file/runtime/.shift-session",
        &format!("{THREAD}\n\n\n\ncodex\n"),
    );
    f.file("shifts/bank-file/STOP", "");
    f
}

/// A shift that goes on with the agent that worked it, on another host: the offer says that this is
/// why, since neither the plan nor the command named one.
#[test]
fn a_paused_shift_that_was_worked_on_another_host_is_offered_no_stay() {
    let f = worked_on_codex("fresh-start-worked-elsewhere");
    assert_eq!(
        stopped(&f, &["--shift", "bank-file"], IN_CLAUDE),
        [
            "ok shift bank-file",
            "ok conversation-size 195478 tokens, above shift.freshSessionAboveTokens 150000: \
             before anything else, say that the agent that worked this shift, codex, works on \
             another host than this conversation's, and offer to start the shift in a new chat on \
             that host instead of the background, since a worker in the background may stop at its \
             first prompt (Nightshift starts Codex's worker with no approval flag, so Codex's own \
             settings decide whether it asks, and at the shipped launch scope no sandbox flag, so \
             they also decide what it may write)",
            "ok next the shift was not started: the owner starts it in the new chat",
        ]
    );
}

/// Start in a conversation goes on with a paused shift there, whichever host worked it last. So the
/// preflight offers the conversation's own model and effort and the stay, where `start-shift` with no
/// `--host` goes on with the worker's host.
#[test]
fn a_paused_shift_that_another_hosts_worker_worked_is_offered_the_conversations_model_by_start() {
    let f = worked_on_codex("fresh-start-worker-elsewhere");
    f.file(
        "shifts/bank-file/runtime/worker-result",
        "host=codex\nmodel=gpt-5.5\neffort=high\nexit=0\n",
    );
    let lines = stopped(&f, &["--shift", "bank-file"], IN_CLAUDE);
    let worked = "say that the agent that worked this shift, codex model gpt-5.5 effort high, \
                  works on another host than this conversation's";
    assert!(lines.iter().any(|line| line.contains(worked)), "{lines:?}");
    let (said, code) = preflight(&f, "claude", BANK_FILE_IN_CLAUDE);
    assert_eq!((size_lines(&said), code), (vec![ABOVE_150000], 0), "{said}");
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
    while !crate::support::read_record(&result).is_ok_and(|t| t.contains("exit=")) {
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

/// Rules that start a worker only at the launch scope the shift recorded.
fn inherit_the_recorded_scope(f: &Fixture) {
    let path = f.project.join(".nightshift/rules.json");
    let mut rules: serde_json::Value =
        serde_json::from_str(&crate::support::read_record(&path).expect("the rules"))
            .expect("their JSON");
    rules["recovery"]["launchScope"] = "inherit-recorded-scope".into();
    f.file("rules.json", &format!("{rules:#}\n"));
}

const NO_SCOPE: &str =
    "the host named no scope for the session this shift was started in, so there is nothing to \
     inherit and no way to show a revival would be no broader";

/// No background is offered on a host that cannot start a worker, whatever its settings grant: the
/// owner starts the shift in a new chat, or stays. The preflight says what the stop says.
#[test]
fn an_agent_of_this_host_that_cannot_be_started_is_offered_a_new_chat_instead_of_the_background() {
    let no_cli = new_chat_since("claude is not installed or not on PATH");
    let no_scope = new_chat_since(NO_SCOPE);
    let not_moved = "ok next the plan has not moved: the owner starts it in the new chat, or run \
                     this again with --no-offer to stay";
    let without_cli = |f: &Fixture| uninstall(f, "claude");
    let without_cli_or_grant = |f: &Fixture| {
        uninstall(f, "claude");
        claude_settings(f, r#"{"theme":"dark"}"#);
    };
    for (name, change, line) in [
        ("cli", &without_cli as &dyn Fn(&Fixture), &no_cli),
        ("grant", &without_cli_or_grant, &no_cli),
        ("scope", &inherit_the_recorded_scope, &no_scope),
    ] {
        let f = waiting(&format!("fresh-unready-{name}"), "");
        change(&f);
        let lines = stopped(&f, &BANK_FILE_HERE, IN_CLAUDE);
        assert_eq!(lines, [line, not_moved], "{name}");

        let f = site(&format!("fresh-unready-{name}-preflight"), &[]);
        claude_settings(&f, GRANTED);
        claude_transcript(&f, &record("conversation", "claude-conversation.jsonl"));
        change(&f);
        let (said, code) = preflight(&f, "claude", &[("CLAUDE_CODE_SESSION_ID", SESSION)]);
        assert_eq!(
            (size_lines(&said), code),
            (vec![line.as_str()], 0),
            "{said}"
        );
    }

    let f = paused("fresh-unready-paused", &[]);
    uninstall(&f, "claude");
    assert_eq!(
        stopped(&f, &BANK_FILE_HERE, IN_CLAUDE),
        [
            "ok shift bank-file",
            &no_cli,
            "ok next the shift was not started: the owner starts it in the new chat, or run this \
             again with --no-offer to stay",
        ]
    );
}

/// An agent on another host that cannot be started has no fresh session to offer and no stay, so
/// the start is refused with both ways out: make that agent ready, or name this conversation's
/// host, which brings its offer. The preflight refuses no start for it, and says the same.
#[test]
fn an_agent_of_another_host_that_cannot_be_started_is_refused_before_any_offer() {
    let main = "codex model gpt-5.5 effort high";
    let names_main = format!("ok main {main}");
    let or_here = "or pass --host claude to start-shift for an agent on this conversation's host";
    let no_cli = [
        "codex is not installed or not on PATH",
        "install and sign in to the codex CLI",
    ];
    let without_cli = |f: &Fixture| uninstall(f, "codex");
    let without_plugin = |f: &Fixture| {
        fs::remove_file(home(f).join(".codex/config.toml")).expect("Codex's settings go");
    };
    for (name, change, [why, repair]) in [
        ("cli", &without_cli as &dyn Fn(&Fixture), no_cli),
        (
            "plugin",
            &without_plugin,
            [
                "codex has no Nightshift plugin, so it cannot run a shift",
                "install or update Nightshift in codex, or choose another agent",
            ],
        ),
        (
            "scope",
            &inherit_the_recorded_scope,
            [
                NO_SCOPE,
                "Resume the shift yourself, or configure permissions directly in the host and set \
                 recovery.launchScope to host-default in .nightshift/rules.json",
            ],
        ),
    ] {
        let f = waiting(
            &format!("fresh-elsewhere-unready-{name}"),
            &format!("- Main: {main}"),
        );
        change(&f);
        assert_eq!(
            untouched(&f, &BANK_FILE, IN_CLAUDE, 1),
            [
                names_main.clone(),
                format!("refuse worker {why}"),
                format!("repair {repair}, {or_here}, then run this again; the plan has not moved"),
            ],
            "{name}"
        );

        let f = main_shift(&format!("fresh-elsewhere-unready-{name}-preflight"), main);
        claude_transcript(&f, &record("conversation", "claude-conversation.jsonl"));
        change(&f);
        let (said, code) = preflight(&f, "claude", &[("CLAUDE_CODE_SESSION_ID", SESSION)]);
        let line = format!(
            "ok conversation-size 195478 tokens, above shift.freshSessionAboveTokens 150000: \
             before anything else, say that the plan's Main agent, {main}, works on another host \
             than this conversation's and cannot be started there: {why} - {repair}, {or_here}"
        );
        assert_eq!(
            (size_lines(&said), code),
            (vec![line.as_str()], 0),
            "{said}"
        );
    }

    let f = waiting("fresh-elsewhere-unready-here", &format!("- Main: {main}"));
    uninstall(&f, "codex");
    let named_here = [&BANK_FILE[..], &["--host", "claude"]].concat();
    assert_eq!(stopped(&f, &named_here, IN_CLAUDE), [ABOVE_150000, ANSWERS]);

    let f = worked_on_codex("fresh-elsewhere-unready-paused");
    uninstall(&f, "codex");
    let [why, repair] = no_cli;
    assert_eq!(
        untouched(&f, &["--shift", "bank-file"], IN_CLAUDE, 1),
        [
            "ok shift bank-file".to_owned(),
            format!("refuse worker {why}"),
            format!("repair {repair}, {or_here}, then run this again; the shift was not started"),
        ]
    );
}

/// Rules that start a worker as its host starts one by default, as the shipped rules do, and rules
/// that start one only at the launch scope the shift recorded.
const STARTS_WORKERS: &str = r#"{"recovery":{"launchScope":"host-default"}}"#;
const STARTS_NONE: &str = r#"{"recovery":{"launchScope":"inherit-recorded-scope"}}"#;

/// The plan Bank file on the agent `main`, beside the settings `member` of Mina's.
fn waiting_with_minas(name: &str, main: &str, member: &str) -> Fixture {
    let f = waiting(name, main);
    f.file("settings/mina.json", member);
    f
}

/// What the start of the plan Bank file with Mina's settings answers, after `ok main`: the size line
/// or the refusal, and what follows it. The start stops, or is refused, and changes nothing.
fn answer_with_minas(f: &Fixture, main: &str, status: i32) -> [String; 2] {
    let by: &[&str] = if main.is_empty() {
        &BANK_FILE_HERE
    } else {
        &BANK_FILE
    };
    let args = [by, &["--settings", "mina"]].concat();
    let mut lines = untouched(f, &args, IN_CLAUDE, status);
    lines.retain(|l| !l.starts_with("ok main ") && l != "ok shift bank-file");
    lines.try_into().expect("two lines")
}

const ON_CODEX: &str = "- Main: codex model gpt-5.5 effort high";
const CODEX_IN_THE_BACKGROUND: &str =
    "ok conversation-size 195478 tokens, above shift.freshSessionAboveTokens 150000: before \
     anything else, say that the plan's Main agent, codex model gpt-5.5 effort high, works on \
     another host than this conversation's, and start the shift in a fresh session in the \
     background - pass start-shift no --host, --model or --effort, so the plan's Main line \
     chooses the agent";
/// The same Main agent when Nightshift starts Codex's own worker for it.
const CODEX_IN_A_NEW_CHAT: &str =
    "ok conversation-size 195478 tokens, above shift.freshSessionAboveTokens 150000: before \
     anything else, say that the plan's Main agent, codex model gpt-5.5 effort high, works on \
     another host than this conversation's, and offer to start the shift in a new chat on that \
     host instead of the background, since a worker in the background may stop at its first prompt \
     (Nightshift starts Codex's worker with no approval flag, so Codex's own settings decide \
     whether it asks, and at the shipped launch scope no sandbox flag, so they also decide what it \
     may write)";
const NEW_CHAT_THERE: &str = "ok next the plan has not moved: the owner starts it in the new chat";

/// The size line of a conversation whose own agent cannot be started in the background for `why`.
fn new_chat_since(why: &str) -> String {
    format!(
        "ok conversation-size 195478 tokens, above shift.freshSessionAboveTokens 150000: before \
         anything else, offer to start the shift in a new chat instead of the background, since no \
         worker can be started in the background ({why}), or to stay in this conversation"
    )
}

/// The member settings a start names are the shift's only once it goes on, and its worker is started
/// by them. So they decide whether the background is offered, whichever way the team's rules decide,
/// and the stop keeps no copy of them, though the shift was armed when it was paused.
#[test]
fn the_member_settings_a_start_names_decide_whether_a_paused_shift_is_offered_the_background() {
    let own_program = r#"{"watchAgent":"bank-agent"}"#;
    let no_scope = new_chat_since(NO_SCOPE);
    let refused = format!("refuse worker {NO_SCOPE}");
    for (name, main, team_starts, member, status, line) in [
        ("starts", "", false, STARTS_WORKERS, 3, ABOVE_150000),
        ("starts-none", "", true, STARTS_NONE, 3, &no_scope),
        ("own-program", "", true, own_program, 3, ABOVE_150000),
        (
            "elsewhere-starts",
            ON_CODEX,
            false,
            STARTS_WORKERS,
            3,
            CODEX_IN_A_NEW_CHAT,
        ),
        (
            "elsewhere-starts-none",
            ON_CODEX,
            true,
            STARTS_NONE,
            1,
            &refused,
        ),
        (
            "elsewhere-own-program",
            ON_CODEX,
            true,
            own_program,
            3,
            CODEX_IN_THE_BACKGROUND,
        ),
    ] {
        let f = waiting_with_minas(&format!("fresh-paused-minas-{name}"), main, member);
        if !team_starts {
            inherit_the_recorded_scope(&f);
        }
        start_and_pause(&f, &[]);
        f.file("shifts/bank-file/runtime/.shift-armed", "");
        if member == own_program {
            uninstall(&f, "claude");
            uninstall(&f, "codex");
            fake_program(&home(&f).join("bin"), "bank-agent", &[]);
        }
        assert_eq!(answer_with_minas(&f, main, status)[0], line, "{name}");
    }
}

/// `--background` asks of a waiting plan twice whether its agent can be started: before the move by
/// the rules as they are, and after it with the member settings the start names among them. The
/// background is offered only when both would pass, and the reason given is that of the one that
/// would not.
#[test]
fn a_waiting_plan_is_offered_the_background_only_when_both_of_its_checks_would_pass() {
    let no_scope = new_chat_since(NO_SCOPE);
    let new_chat =
        "ok next the plan has not moved: the owner starts it in the new chat, or run this \
                    again with --no-offer to stay";
    let refused = format!("refuse worker {NO_SCOPE}");
    let or_here = "or pass --host claude to start-shift for an agent on this conversation's host, \
                   then run this again; the plan has not moved";
    let set_it = format!(
        "repair Resume the shift yourself, or configure permissions directly in the host and set \
         recovery.launchScope to host-default in .nightshift/rules.json, {or_here}"
    );
    let no_cli = "refuse worker codex is not installed or not on PATH";
    let install = format!("repair install and sign in to the codex CLI, {or_here}");
    let own_program = r#"{"watchAgent":"bank-agent"}"#;
    for (name, main, team_starts, member, status, lines) in [
        ("both", "", true, STARTS_WORKERS, 3, [ABOVE_150000, ANSWERS]),
        (
            "both-elsewhere",
            ON_CODEX,
            true,
            STARTS_WORKERS,
            3,
            [CODEX_IN_A_NEW_CHAT, NEW_CHAT_THERE],
        ),
        ("second", "", true, STARTS_NONE, 3, [&no_scope, new_chat]),
        (
            "second-elsewhere",
            ON_CODEX,
            true,
            STARTS_NONE,
            1,
            [&refused, &set_it],
        ),
        ("first", "", false, STARTS_WORKERS, 3, [&no_scope, new_chat]),
        (
            "first-elsewhere",
            ON_CODEX,
            true,
            own_program,
            1,
            [no_cli, &install],
        ),
    ] {
        let f = waiting_with_minas(&format!("fresh-waiting-minas-{name}"), main, member);
        if !team_starts {
            inherit_the_recorded_scope(&f);
        }
        if member == own_program {
            uninstall(&f, "codex");
            fake_program(&home(&f).join("bin"), "bank-agent", &[]);
        }
        assert_eq!(answer_with_minas(&f, main, status), lines, "{name}");
    }
}

/// A shift takes down the launch scope of the session it is started in, so where the rules start a
/// worker only at that scope, a plan not started yet is answered by this session's: a scope
/// Nightshift restores passes, and Codex's own reason for a new chat follows; a scope it does not
/// restore is the reason given.
#[test]
fn a_plan_not_started_yet_is_checked_at_the_scope_of_this_session() {
    let f = waiting_with_minas("fresh-waiting-own-scope", "", STARTS_NONE);
    codex_conversation(&f, None);
    let args = [&BANK_FILE[..], &["--host", "codex", "--settings", "mina"]].concat();
    let within = |scope| {
        let in_codex = [
            ("NIGHTSHIFT_HOST", "codex"),
            ("CODEX_THREAD_ID", THREAD),
            ("CODEX_SANDBOX_MODE", scope),
        ];
        stopped(&f, &args, &in_codex).swap_remove(0)
    };
    let above = "ok conversation-size 200000 tokens, above shift.freshSessionAboveTokens 150000: \
                 before anything else, offer to start the shift in a ";
    assert_eq!(
        within("workspace-write"),
        format!(
            "{above}new chat instead of the background, since a worker in the background may stop \
             at its first prompt (Nightshift starts Codex's worker with no approval flag, so \
             Codex's own settings decide whether it asks, and at the shipped launch scope no \
             sandbox flag, so they also decide what it may write), or to stay in this \
             conversation"
        )
    );
    assert_eq!(
        within("seatbelt"),
        format!(
            "{above}new chat instead of the background, since no worker can be started in the \
             background (the shift was started under 'seatbelt', which Nightshift does not restore \
             automatically), or to stay in this conversation"
        )
    );
}

/// A worker that would stop at its first prompt is not offered: the owner starts the plan in a new
/// chat, or stays, unless the agent works on another host.
#[test]
fn a_plan_whose_worker_would_ask_first_is_offered_a_new_chat() {
    let asks = r#"{"theme":"dark"}"#;
    let f = waiting("fresh-start-asks-first", "");
    claude_settings(&f, asks);
    let settings = shown_claude_settings(&f);
    assert_eq!(
        stopped(&f, &BANK_FILE_HERE, IN_CLAUDE),
        [
            &format!(
                "ok conversation-size 195478 tokens, above shift.freshSessionAboveTokens 150000: \
                 before anything else, offer to start the shift in a new chat instead of the \
                 background, since a worker in the background would stop at its first prompt \
                 ({settings} grants no headless permissions), or to stay in this conversation"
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
    let settings = shown_claude_settings(&f);
    assert_eq!(
        stopped(&f, &BANK_FILE, &in_codex),
        [
            &format!("ok main {main}"),
            &format!(
                "ok conversation-size 200000 tokens, above shift.freshSessionAboveTokens 150000: \
                 before anything else, say that the plan's Main agent, {main}, works on another \
                 host than this conversation's, and offer to start the shift in a new chat on \
                 that host instead of the background, since a worker in the background would stop \
                 at its first prompt ({settings} grants no headless permissions)"
            ),
            "ok next the plan has not moved: the owner starts it in the new chat",
        ]
    );
}

/// A shift that works in a worktree of its own, which Start has yet to make, reads only the settings
/// committed in the checkout, beside the owner's own: a grant the checkout holds uncommitted never
/// reaches its worker, so Start offers a new chat, for a plan that waits and for the shift in hand.
/// A grant committed there is the worker's, and the background is offered.
#[test]
fn a_shift_whose_new_worktree_holds_no_grant_is_offered_a_new_chat() {
    let f = site("fresh-worktree-grant", &[("isolation", "worktree".into())]);
    with_a_waiting_plan(&f, "");
    claude_settings(&f, r#"{"theme":"dark"}"#);
    let checkout = f.project.join(".claude");
    fs::create_dir_all(&checkout).expect("the checkout's Claude Code folder");
    crate::support::write_record(checkout.join("settings.local.json"), GRANTED)
        .expect("an uncommitted grant");
    let asks = format!(
        "ok conversation-size 195478 tokens, above shift.freshSessionAboveTokens 150000: before \
         anything else, offer to start the shift in a new chat instead of the background, since a \
         worker in the background would stop at its first prompt ({} grants no headless \
         permissions), or to stay in this conversation",
        shown_claude_settings(&f)
    );
    assert_eq!(
        stopped(&f, &BANK_FILE_HERE, IN_CLAUDE),
        [
            asks.clone(),
            "ok next the plan has not moved: the owner starts it in the new chat, or run this \
             again with --no-offer to stay"
                .to_owned(),
        ]
    );
    let in_hand = || {
        let (said, code) = preflight(&f, "claude", &[("CLAUDE_CODE_SESSION_ID", SESSION)]);
        assert_eq!(code, 0, "{said}");
        size_lines(&said)
            .into_iter()
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };
    assert_eq!(in_hand(), [asks], "the shift in hand");

    crate::support::write_record(checkout.join("settings.json"), GRANTED)
        .expect("a grant to commit");
    git(&f.project, &["add", "-f", ".claude/settings.json"]);
    git(
        &f.project,
        &["commit", "-q", "-m", "grant the night's worker"],
    );
    let lines = stopped(&f, &BANK_FILE_HERE, IN_CLAUDE);
    assert_eq!(size_lines(&lines.join("\n")), [ABOVE_150000]);
    assert_eq!(in_hand(), [ABOVE_150000], "the shift in hand");
}

/// A plan Start moves out of a repository works in a worktree of its own, whatever the team's
/// rules say, unless its own rules say where it works: so a grant the checkout holds uncommitted
/// never reaches its worker, unless its own rules keep it in the checkout.
#[test]
fn a_plan_that_moves_into_a_worktree_of_its_own_is_offered_a_new_chat_without_a_committed_grant() {
    let f = waiting("fresh-moved-worktree-grant", "");
    claude_settings(&f, r#"{"theme":"dark"}"#);
    let checkout = f.project.join(".claude");
    fs::create_dir_all(&checkout).expect("the checkout's Claude Code folder");
    crate::support::write_record(checkout.join("settings.local.json"), GRANTED)
        .expect("an uncommitted grant");
    assert_eq!(
        stopped(&f, &BANK_FILE_HERE, IN_CLAUDE),
        [
            format!(
                "ok conversation-size 195478 tokens, above shift.freshSessionAboveTokens 150000: \
                 before anything else, offer to start the shift in a new chat instead of the \
                 background, since a worker in the background would stop at its first prompt ({} \
                 grants no headless permissions), or to stay in this conversation",
                shown_claude_settings(&f)
            ),
            "ok next the plan has not moved: the owner starts it in the new chat, or run this \
             again with --no-offer to stay"
                .to_owned(),
        ]
    );

    f.file(
        "plans/bank-file/rules.json",
        "{\"shift\":{\"isolation\":\"none\"}}\n",
    );
    let lines = stopped(&f, &BANK_FILE_HERE, IN_CLAUDE);
    assert_eq!(size_lines(&lines.join("\n")), [ABOVE_150000]);
}

/// A plan that waits with rules of its own that do not say where it works has never been started,
/// so Start writes into them as it moves it that it works in a worktree of its own: with the grant
/// only in the checkout's uncommitted settings, Start offers it a new chat, and once it has moved,
/// its rules say so beside what they said already.
#[test]
fn a_waiting_plan_whose_own_rules_name_no_isolation_moves_into_a_worktree_of_its_own() {
    let f = waiting("fresh-moved-own-rules-worktree", "");
    claude_settings(&f, r#"{"theme":"dark"}"#);
    let checkout = f.project.join(".claude");
    fs::create_dir_all(&checkout).expect("the checkout's Claude Code folder");
    crate::support::write_record(checkout.join("settings.local.json"), GRANTED)
        .expect("an uncommitted grant");
    f.file("plans/bank-file/rules.json", STARTS_WORKERS);
    assert_eq!(
        stopped(&f, &BANK_FILE_HERE, IN_CLAUDE),
        [
            format!(
                "ok conversation-size 195478 tokens, above shift.freshSessionAboveTokens 150000: \
                 before anything else, offer to start the shift in a new chat instead of the \
                 background, since a worker in the background would stop at its first prompt ({} \
                 grants no headless permissions), or to stay in this conversation",
                shown_claude_settings(&f)
            ),
            "ok next the plan has not moved: the owner starts it in the new chat, or run this \
             again with --no-offer to stay"
                .to_owned(),
        ]
    );
    let stay = [&BANK_FILE_HERE[..], &["--no-offer"]].concat();
    let (said, code) = start_shift(&f, &stay, IN_CLAUDE);
    assert_eq!(code, 0, "{said}");
    let moved = f.project.join(".nightshift/shifts/bank-file/rules.json");
    let rules: serde_json::Value =
        serde_json::from_str(&crate::support::read_record(&moved).expect("the moved rules"))
            .expect("JSON");
    assert_eq!(
        (
            &rules["shift"]["isolation"],
            &rules["recovery"]["launchScope"]
        ),
        (&"worktree".into(), &"host-default".into()),
        "{rules}"
    );
}

/// A shift in artifact mode works in the project's own folder, whatever `shift.isolation` says, so
/// its worker reads a grant the checkout holds uncommitted: Start offers the background, for a plan
/// that waits and for the shift in hand.
#[test]
fn a_shift_in_artifact_mode_is_offered_the_background_on_a_grant_its_folder_holds_uncommitted() {
    let f = site("fresh-artifact-grant", &[("isolation", "worktree".into())]);
    with_a_waiting_plan(&f, "");
    claude_settings(&f, r#"{"theme":"dark"}"#);
    f.file("runtime/work-mode", "artifact\n");
    let checkout = f.project.join(".claude");
    fs::create_dir_all(&checkout).expect("the checkout's Claude Code folder");
    crate::support::write_record(checkout.join("settings.local.json"), GRANTED)
        .expect("an uncommitted grant");
    assert_eq!(
        stopped(&f, &BANK_FILE_HERE, IN_CLAUDE),
        [ABOVE_150000, ANSWERS],
        "the plan that waits"
    );
    let (said, code) = preflight(&f, "claude", &[("CLAUDE_CODE_SESSION_ID", SESSION)]);
    assert_eq!(
        (size_lines(&said), code),
        (vec![ABOVE_150000], 0),
        "the shift in hand: {said}"
    );
}

/// A plan in artifact mode works in the project's own folder, so Start offers it the background on
/// a grant the checkout holds uncommitted, and the rules it moves with say nothing of where it works.
#[test]
fn a_plan_in_artifact_mode_is_offered_the_background_and_moves_without_isolation_of_its_own() {
    let f = waiting("fresh-artifact-moves", "");
    claude_settings(&f, r#"{"theme":"dark"}"#);
    f.file("runtime/work-mode", "artifact\n");
    let checkout = f.project.join(".claude");
    fs::create_dir_all(&checkout).expect("the checkout's Claude Code folder");
    crate::support::write_record(checkout.join("settings.local.json"), GRANTED)
        .expect("an uncommitted grant");
    assert_eq!(
        stopped(&f, &BANK_FILE_HERE, IN_CLAUDE),
        [ABOVE_150000, ANSWERS]
    );
    let stay = [&BANK_FILE_HERE[..], &["--no-offer"]].concat();
    let (said, code) = start_shift(&f, &stay, IN_CLAUDE);
    assert_eq!(code, 0, "{said}");
    let own = f.project.join(".nightshift/shifts/bank-file/rules.json");
    let kept = crate::support::read_record(&own).unwrap_or_default();
    assert!(!kept.contains("isolation"), "{}: {kept}", own.display());
}

/// In a worktree Start has yet to make, the offer counts a grant where the preflight's permissions
/// check counts one, so the two agree: a grant only in the owner's `settings.local.json`, or
/// committed settings that say `defaultMode` `auto` or name `allowedTools` with no allow list, get
/// the new chat where the same preflight warns, for a plan that waits and for the shift in hand.
#[test]
fn a_shift_whose_new_worktree_the_preflight_finds_no_grant_for_is_offered_a_new_chat() {
    let committed = |text: &'static str| {
        move |f: &Fixture| {
            let checkout = f.project.join(".claude");
            fs::create_dir_all(&checkout).expect("the checkout's Claude Code folder");
            crate::support::write_record(checkout.join("settings.json"), text)
                .expect("settings to commit");
            git(&f.project, &["add", "-f", ".claude/settings.json"]);
            git(&f.project, &["commit", "-q", "-m", "the team's settings"]);
        }
    };
    let in_the_owners_local_settings = |f: &Fixture| {
        crate::support::write_record(home(f).join(".claude/settings.local.json"), GRANTED)
            .expect("the owner's local settings");
    };
    for (name, change) in [
        (
            "owners-local",
            &in_the_owners_local_settings as &dyn Fn(&Fixture),
        ),
        (
            "committed-auto",
            &committed(r#"{"permissions":{"defaultMode":"auto"}}"#),
        ),
        (
            "committed-allowed-tools",
            &committed(r#"{"allowedTools":[]}"#),
        ),
    ] {
        let f = site(
            &format!("fresh-worktree-unread-{name}"),
            &[("isolation", "worktree".into())],
        );
        with_a_waiting_plan(&f, "");
        claude_settings(&f, r#"{"theme":"dark"}"#);
        change(&f);
        let asks = format!(
            "ok conversation-size 195478 tokens, above shift.freshSessionAboveTokens 150000: \
             before anything else, offer to start the shift in a new chat instead of the \
             background, since a worker in the background would stop at its first prompt ({} \
             grants no headless permissions), or to stay in this conversation",
            shown_claude_settings(&f)
        );
        assert_eq!(
            stopped(&f, &BANK_FILE_HERE, IN_CLAUDE),
            [
                asks.clone(),
                "ok next the plan has not moved: the owner starts it in the new chat, or run this \
                 again with --no-offer to stay"
                    .to_owned(),
            ],
            "{name}: the plan that waits"
        );
        let (said, code) = preflight(&f, "claude", &[("CLAUDE_CODE_SESSION_ID", SESSION)]);
        assert_eq!(code, 0, "{said}");
        assert!(
            said.lines().any(|l| l.starts_with(
                "warn permissions no frictionless grant in the new worktree's .claude"
            )),
            "{name}: the preflight warns: {said}"
        );
        assert_eq!(size_lines(&said), [asks], "{name}: the shift in hand");
    }
}

/// Claude Code ignores the settings committed in a repository it has not trusted, so in a worktree
/// Start has yet to make there, the offer counts no grant in them, as the preflight's permissions
/// check counts none: the new chat, where the same preflight warns that the grant is ignored, for a
/// plan that waits and for the shift in hand.
#[test]
fn a_grant_committed_in_a_repository_claude_code_has_not_trusted_gets_the_new_chat() {
    let f = site(
        "fresh-worktree-untrusted",
        &[("isolation", "worktree".into())],
    );
    with_a_waiting_plan(&f, "");
    claude_settings(&f, r#"{"theme":"dark"}"#);
    let checkout = f.project.join(".claude");
    fs::create_dir_all(&checkout).expect("the checkout's Claude Code folder");
    crate::support::write_record(checkout.join("settings.json"), GRANTED)
        .expect("settings to commit");
    git(&f.project, &["add", "-f", ".claude/settings.json"]);
    git(&f.project, &["commit", "-q", "-m", "the team's settings"]);
    let common = Command::new("git")
        .args(["rev-parse", "--path-format=absolute", "--git-common-dir"])
        .current_dir(&f.project)
        .output()
        .expect("git runs");
    let root = String::from_utf8_lossy(&common.stdout)
        .trim_end()
        .trim_end_matches("/.git")
        .to_owned();
    let untrusted = serde_json::json!({"projects": {root: {"hasTrustDialogAccepted": false}}});
    crate::support::write_record(home(&f).join(".claude.json"), untrusted.to_string())
        .expect("Claude Code's state");
    let asks = format!(
        "ok conversation-size 195478 tokens, above shift.freshSessionAboveTokens 150000: before \
         anything else, offer to start the shift in a new chat instead of the background, since a \
         worker in the background would stop at its first prompt ({} grants no headless \
         permissions), or to stay in this conversation",
        shown_claude_settings(&f)
    );
    assert_eq!(
        stopped(&f, &BANK_FILE_HERE, IN_CLAUDE),
        [
            asks.clone(),
            "ok next the plan has not moved: the owner starts it in the new chat, or run this \
             again with --no-offer to stay"
                .to_owned(),
        ],
        "the plan that waits"
    );
    let (said, code) = preflight(&f, "claude", &[("CLAUDE_CODE_SESSION_ID", SESSION)]);
    assert_eq!(code, 0, "{said}");
    assert!(
        said.lines()
            .any(|l| l.starts_with("warn permissions the grant in ")
                && l.contains(
                    "/.claude/settings.json as committed is ignored: Claude Code has not trusted "
                )),
        "the preflight warns: {said}"
    );
    assert_eq!(size_lines(&said), [asks], "the shift in hand");
}

/// A shift in hand that Start has never placed, with no rules of its own, is given a worktree of
/// its own as Start writes its rules, as a plan it moves is, though the team's rules say it works
/// in place. So with the grant only in the checkout's uncommitted settings, Start offers it a new
/// chat, unless tonight's policy says it works in place.
#[test]
fn a_shift_in_hand_never_placed_is_offered_a_new_chat_without_a_committed_grant() {
    let f = site("fresh-in-hand-never-placed", &[]);
    claude_settings(&f, r#"{"theme":"dark"}"#);
    claude_transcript(&f, &record("conversation", "claude-conversation.jsonl"));
    let checkout = f.project.join(".claude");
    fs::create_dir_all(&checkout).expect("the checkout's Claude Code folder");
    crate::support::write_record(checkout.join("settings.local.json"), GRANTED)
        .expect("an uncommitted grant");
    let asks = format!(
        "ok conversation-size 195478 tokens, above shift.freshSessionAboveTokens 150000: before \
         anything else, offer to start the shift in a new chat instead of the background, since a \
         worker in the background would stop at its first prompt ({} grants no headless \
         permissions), or to stay in this conversation",
        shown_claude_settings(&f)
    );
    let night = ["--shift", "night", "--host", "claude"];
    assert_eq!(
        stopped(&f, &night, IN_CLAUDE),
        [
            "ok shift night".to_owned(),
            asks.clone(),
            "ok next the shift was not started: the owner starts it in the new chat, or run this \
             again with --no-offer to stay"
                .to_owned(),
        ],
        "start-shift"
    );
    let (said, code) = preflight(&f, "claude", &[("CLAUDE_CODE_SESSION_ID", SESSION)]);
    assert_eq!(
        (size_lines(&said), code),
        (vec![asks.as_str()], 0),
        "the preflight: {said}"
    );
    f.file("shifts/night/runtime/shift-policy.json", COMPOSED_POLICY);
    let (said, code) = preflight(&f, "claude", &[("CLAUDE_CODE_SESSION_ID", SESSION)]);
    assert_eq!(
        (size_lines(&said), code),
        (vec![ABOVE_150000], 0),
        "tonight's policy says it works in place: {said}"
    );
}

/// A policy for tonight says where the shift works only when Start keeps it. One Start sets aside,
/// one that is not JSON or one whose shift the archive has already filed, says nothing: the shift
/// arms from its rules. So a shift in hand never placed is given a worktree of its own as Start
/// writes them, or works where rules of its own say, and with the grant only in the checkout's
/// uncommitted settings, Start offers it a new chat; under a policy it keeps that says the shift
/// works in place, the background.
#[test]
fn a_policy_for_tonight_says_where_the_shift_works_only_when_start_keeps_it() {
    let in_a_worktree = r#"{"shift":{"isolation":"worktree"}}"#;
    let (mut said_by_case, mut asked_by_case) = (Vec::new(), Vec::new());
    for (name, policy, filed, own) in [
        ("not-json", "{ not json\n", false, None),
        ("filed", COMPOSED_POLICY, true, None),
        (
            "filed-own-rules",
            COMPOSED_POLICY,
            true,
            Some(in_a_worktree),
        ),
        ("kept", COMPOSED_POLICY, false, None),
    ] {
        let f = site(&format!("fresh-policy-set-aside-{name}"), &[]);
        claude_settings(&f, r#"{"theme":"dark"}"#);
        claude_transcript(&f, &record("conversation", "claude-conversation.jsonl"));
        let checkout = f.project.join(".claude");
        fs::create_dir_all(&checkout).expect("the checkout's Claude Code folder");
        crate::support::write_record(checkout.join("settings.local.json"), GRANTED)
            .expect("an uncommitted grant");
        f.file("shifts/night/runtime/shift-policy.json", policy);
        if filed {
            f.file(
                "archive/2026-12-12-night/shift-policy-9f2c40ab77e51d63.json",
                policy,
            );
        }
        if let Some(rules) = own {
            f.file("shifts/night/rules.json", rules);
        }
        let asks = format!(
            "ok conversation-size 195478 tokens, above shift.freshSessionAboveTokens 150000: \
             before anything else, offer to start the shift in a new chat instead of the \
             background, since a worker in the background would stop at its first prompt ({} \
             grants no headless permissions), or to stay in this conversation",
            shown_claude_settings(&f)
        );
        let (said, code) = start_shift(&f, &["--shift", "night", "--host", "claude"], IN_CLAUDE);
        let lines: Vec<String> = said.lines().map(str::to_owned).collect();
        said_by_case.push((name, lines, code));
        let asked = if name == "kept" {
            vec![
                "ok shift night".to_owned(),
                ABOVE_150000.to_owned(),
                "ok next the shift was not started: run this again with --background --model \
                 claude-opus-5-5 --effort high for the fresh session, or with --no-offer to stay"
                    .to_owned(),
            ]
        } else {
            vec![
                "ok shift night".to_owned(),
                asks,
                "ok next the shift was not started: the owner starts it in the new chat, or run \
                 this again with --no-offer to stay"
                    .to_owned(),
            ]
        };
        asked_by_case.push((name, asked, 3));
    }
    assert_eq!(said_by_case, asked_by_case);
}

/// A shift Start goes on with keeps the rules file of its own as it is, so it works where that file
/// and the team's rules say: in place, where the checkout's uncommitted grant is read.
#[test]
fn a_shift_that_goes_on_with_rules_of_its_own_is_offered_the_background_on_an_uncommitted_grant() {
    let f = site("fresh-in-hand-goes-on", &[]);
    claude_settings(&f, r#"{"theme":"dark"}"#);
    claude_transcript(&f, &record("conversation", "claude-conversation.jsonl"));
    let checkout = f.project.join(".claude");
    fs::create_dir_all(&checkout).expect("the checkout's Claude Code folder");
    crate::support::write_record(checkout.join("settings.local.json"), GRANTED)
        .expect("an uncommitted grant");
    f.file("shifts/night/rules.json", STARTS_WORKERS);
    f.file(
        "shifts/night/plan-record.md",
        "# Bank import\n\n- started · Sam · shift night\n",
    );
    let (said, code) = preflight(&f, "claude", &[("CLAUDE_CODE_SESSION_ID", SESSION)]);
    assert_eq!((size_lines(&said), code), (vec![ABOVE_150000], 0), "{said}");
}

/// A shift that was told to stop, that has ended, or whose usage holds marks was worked before, as
/// one its plan's record says was started was, so Start goes on with it and keeps its rules file of
/// its own as it is: it works where that file and the team's rules say, in place, where the
/// checkout's uncommitted grant is read, and is offered the background.
#[test]
fn a_shift_told_to_stop_ended_or_with_marks_goes_on_and_is_offered_the_background() {
    let (mut said_by_case, mut offered_by_case) = (Vec::new(), Vec::new());
    for (name, file, text) in [
        ("stop", "shifts/night/STOP", ""),
        ("ended", "shifts/night/runtime/.ended", ""),
        ("marks", "shifts/night/runtime/usage/marks.tsv", "1\t2\n"),
    ] {
        let f = site(&format!("fresh-in-hand-worked-{name}"), &[]);
        claude_settings(&f, r#"{"theme":"dark"}"#);
        claude_transcript(&f, &record("conversation", "claude-conversation.jsonl"));
        let checkout = f.project.join(".claude");
        fs::create_dir_all(&checkout).expect("the checkout's Claude Code folder");
        crate::support::write_record(checkout.join("settings.local.json"), GRANTED)
            .expect("an uncommitted grant");
        f.file("shifts/night/rules.json", STARTS_WORKERS);
        f.file(file, text);
        let (said, code) = start_shift(&f, &["--shift", "night", "--host", "claude"], IN_CLAUDE);
        let lines: Vec<String> = said.lines().map(str::to_owned).collect();
        said_by_case.push((name, lines, code));
        let offered = vec![
            "ok shift night".to_owned(),
            ABOVE_150000.to_owned(),
            "ok next the shift was not started: run this again with --background --model \
             claude-opus-5-5 --effort high for the fresh session, or with --no-offer to stay"
                .to_owned(),
        ];
        offered_by_case.push((name, offered, 3));
    }
    assert_eq!(said_by_case, offered_by_case);
}

/// What the conversation's record does not name, the owner is asked for, and the start is run again
/// with the answer.
#[test]
fn a_start_whose_conversation_names_no_model_or_effort_takes_them_from_the_owner() {
    let model = r#""model":"claude-opus-5-5","#;
    let effort = r#","effort":"high""#;
    for (name, unsaid, adds) in [
        (
            "fresh-start-no-effort",
            &[effort][..],
            "--background --model claude-opus-5-5 and the --effort the owner names",
        ),
        (
            "fresh-start-no-model",
            &[model],
            "--background --effort high and the --model the owner names",
        ),
        (
            "fresh-start-neither",
            &[model, effort],
            "--background and the --model and --effort the owner names",
        ),
    ] {
        let f = waiting(name, "");
        let call = unsaid
            .iter()
            .fold(CLAUDE_CALL.to_owned(), |call, said| call.replace(said, ""));
        claude_transcript(&f, &call);
        let lines = stopped(&f, &BANK_FILE_HERE, IN_CLAUDE);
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

/// The folders a preflight set aside in the shift `shift` as a past run's readings.
fn set_aside(f: &Fixture, shift: &str) -> Vec<String> {
    let runtime = f
        .project
        .join(format!(".nightshift/shifts/{shift}/runtime"));
    fs::read_dir(runtime)
        .expect("the runtime folder")
        .map(|e| {
            e.expect("an entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .filter(|name| name.starts_with("usage-"))
        .collect()
}

/// The size kept for the morning page is no reading: a shift made ready and never armed, made
/// ready again, has nothing set aside, as when no size was kept, whether the conversation is within
/// the owner's threshold or above it. The size stays kept.
#[test]
fn a_shift_made_ready_again_sets_no_size_aside_as_readings() {
    for (name, shift) in [
        ("fresh-ready-again", vec![]),
        (
            "fresh-ready-again-within",
            vec![("freshSessionAboveTokens", 300_000.into())],
        ),
    ] {
        let f = site(name, &shift);
        claude_transcript(&f, &record("conversation", "claude-conversation.jsonl"));
        let night = ["--shift", "night", "--host", "claude", "--no-offer"];
        for step in [
            "the first preflight",
            "the preflight again",
            "start-shift",
            "the preflight after it",
        ] {
            let (said, _) = if step == "start-shift" {
                start_shift(&f, &night, IN_CLAUDE)
            } else {
                preflight(&f, "claude", IN_CLAUDE)
            };
            assert!(
                step == "start-shift" || said.contains("ok markers none\n"),
                "{name}, {step}: {said}"
            );
            assert_eq!(
                set_aside(&f, "night"),
                Vec::<String>::new(),
                "{name}, {step}"
            );
        }
        let kept = f
            .project
            .join(".nightshift/shifts/night/runtime/usage/conversation-at-start");
        assert!(kept.is_file(), "{name}");
    }
}

/// A paused shift whose usage folder holds only the size kept at start took no reading, so the Start
/// that picks it up again records no pause where it broke off, as when no size was kept.
#[test]
fn a_paused_shift_holding_only_its_size_at_start_records_no_break() {
    let f = site("fresh-paused-size-only", &[]);
    f.file("shifts/night/STOP", "");
    f.file(
        "shifts/night/runtime/.shift-pulse",
        &format!("1797000000 {SESSION}\n"),
    );
    f.file(
        "shifts/night/runtime/usage/conversation-at-start",
        &format!("90000\t{SESSION}\n"),
    );
    let (said, code) = preflight(&f, "claude", &[]);
    assert_eq!(code, 0, "{said}");
    let usage = f.project.join(".nightshift/shifts/night/runtime/usage");
    for pause in ["pause-open", "pauses.tsv"] {
        assert!(!usage.join(pause).exists(), "{pause}: {said}");
    }
}

/// A start in the background refused after its preflight, then run again as its repair says, sets
/// no size aside as readings either.
#[cfg(unix)]
#[test]
fn a_background_start_refused_and_run_again_sets_no_size_aside_as_readings() {
    let f = ready_for_the_background("fresh-refused-again");
    claude_transcript(&f, &record("conversation", "claude-conversation.jsonl"));
    let (said, code) = preflight(&f, "claude", IN_CLAUDE);
    assert_eq!(code, 0, "{said}");
    let yes = ["--shift", "night", "--host", "claude", "--background"];
    uninstall(&f, "claude");
    let (said, code) = start_shift(&f, &yes, IN_CLAUDE);
    assert!(
        code == 1 && said.contains("refuse worker claude is not installed"),
        "{said}"
    );
    assert_eq!(set_aside(&f, "night"), Vec::<String>::new(), "{said}");
    crate::agents_gone::stand_in(&f, &home(&f).join("bin/claude"), RECORDING_CLAUDE);
    let (said, code) = start_shift(&f, &yes, IN_CLAUDE);
    assert_eq!(code, 0, "{said}");
    assert_eq!(set_aside(&f, "night"), Vec::<String>::new(), "{said}");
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
        serde_json::from_str(&crate::support::read_record(&path).expect("the rules"))
            .expect("their JSON");
    rules["receipts"]["usage"] = "off".into();
    f.file("rules.json", &format!("{rules:#}\n"));
    claude_settings(&f, GRANTED);
    claude_transcript(&f, &record("conversation", "claude-conversation.jsonl"));
    let (said, code) = preflight(&f, "claude", IN_CLAUDE);
    assert_eq!(code, 0, "{said}");
    worked_in(&f, "night", "claude", SESSION);
    assert_eq!(started_with(&f, "night"), Vec::<String>::new());
}

/// A command of the Codex conversation `THREAD`.
const IN_CODEX: &[(&str, &str)] = &[("NIGHTSHIFT_HOST", "codex"), ("CODEX_THREAD_ID", THREAD)];

/// The turn that names the Codex conversation's model and effort.
const CODEX_TURN: &str = r#"{"timestamp":"2026-12-20T09:00:01.000Z","type":"turn_context","payload":{"cwd":"/w/bank-import","approval_policy":"on-request","model":"gpt-5.5","effort":"high","summary":"auto"}}"#;

/// The offer the owner reads in the Codex conversation of 200000 tokens, for Start of Bank file.
const CODEX_OWNER_OFFER: &str = "This chat holds 200,000 tokens, above your limit of 150,000, and \
every step of a shift here would read them all again.\nNothing has started.\n\nOpen a new chat in \
this project and paste:\n  $nightshift:start bank-file\n\nTo stay here, paste it in this chat \
instead. Nothing starts here until you do.\n\nThe background isn't offered: a Codex worker may \
stop at its first prompt, with nobody there to answer.\n";

/// The plan Bank file waiting, in a Codex conversation of 200000 tokens.
fn waiting_in_codex(name: &str) -> Fixture {
    let f = waiting(name, "");
    codex_conversation(&f, Some(CODEX_TURN));
    f
}

/// `ns hook` of `host` and `name` in `f`, with `payload` on stdin.
fn hook(f: &Fixture, host: &str, name: &str, payload: &str) -> (String, i32) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ns"));
    command
        .args(["hook", host, name])
        .current_dir(&f.project)
        .env("HOME", home(f))
        .env("XDG_CONFIG_HOME", home(f).join(".config"))
        .env("PATH", system_path(&home(f).join("bin")))
        .env("NIGHTSHIFT_PLUGIN_ROOT", plugin_root())
        .env_remove("NIGHTSHIFT_SHIFT")
        .env_remove("NIGHTSHIFT_REVIVAL")
        .env_remove("CLAUDE_PROJECT_DIR")
        .env_remove("CODEX_PROJECT_DIR")
        .env_remove("CLAUDE_CONFIG_DIR")
        .env_remove("CODEX_HOME");
    let (out, err, code) = execute(command, Some(payload.as_bytes()));
    (format!("{out}{err}"), code)
}

/// A `UserPromptSubmit` payload of `prompt` in conversation `session`.
fn typed(f: &Fixture, session: &str, prompt: &str) -> String {
    serde_json::json!({
        "session_id": session,
        "hook_event_name": "UserPromptSubmit",
        "prompt": prompt,
        "cwd": f.project.to_string_lossy(),
    })
    .to_string()
}

/// In a big Codex conversation whose hooks have run, a typed Start is turned back with the offer,
/// and the plan stays where it waits.
#[test]
fn a_typed_start_in_a_big_codex_conversation_shows_the_owner_the_offer() {
    let f = waiting_in_codex("fresh-codex-typed-start");
    let (said, code) = hook(
        &f,
        "codex",
        "prompt-submit",
        &typed(&f, THREAD, "$nightshift:start bank-file"),
    );
    assert_eq!(code, 0, "{said}");
    let reply: serde_json::Value = serde_json::from_str(said.trim()).expect("the hook's JSON");
    assert_eq!(reply["decision"], "block", "{said}");
    assert_eq!(reply["reason"], CODEX_OWNER_OFFER, "{said}");
    assert!(
        f.project.join(".nightshift/plans/bank-file").exists(),
        "the plan stays where it waits"
    );
}

/// Sending Start again in that conversation stays: the prompt goes through, and `--no-offer` starts
/// the shift here.
#[test]
fn sending_start_again_in_that_codex_conversation_stays_here() {
    let f = waiting_in_codex("fresh-codex-typed-stay");
    let first = typed(&f, THREAD, "$nightshift:start bank-file");
    let (said, code) = hook(&f, "codex", "prompt-submit", &first);
    assert_eq!(code, 0, "{said}");
    let args = [&BANK_FILE[..], &["--host", "codex"]].concat();
    let (said, code) = start_shift(&f, &args, IN_CODEX);
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("fresh-session offer"), "{said}");
    let (said, code) = hook(&f, "codex", "prompt-submit", &first);
    assert_eq!(code, 0, "{said}");
    assert!(
        !said.contains("\"decision\":\"block\""),
        "the second Start is not turned back: {said}"
    );
    let stay = [&BANK_FILE[..], &["--host", "codex", "--no-offer"]].concat();
    let (said, code) = start_shift(&f, &stay, IN_CODEX);
    assert_eq!(code, 0, "{said}");
    assert!(said.lines().any(|l| l == "ok shift bank-file"), "{said}");
}

/// After `start-shift` stops for the offer, the pulse shows the owner the same text a typed Start
/// shows, and tells the model they have it.
#[test]
fn a_start_in_plain_words_shows_the_owner_the_same_codex_offer() {
    let f = waiting_in_codex("fresh-codex-plain-start");
    let hello = typed(&f, THREAD, "start the bank file plan");
    let (said, code) = hook(&f, "codex", "prompt-submit", &hello);
    assert_eq!(code, 0, "{said}");
    let args = [&BANK_FILE[..], &["--host", "codex"]].concat();
    let (said, code) = start_shift(&f, &args, IN_CODEX);
    assert_eq!(code, 3, "{said}");
    assert!(
        f.project.join(".nightshift/plans/bank-file").exists(),
        "{said}"
    );
    let payload = serde_json::json!({
        "session_id": THREAD,
        "hook_event_name": "PostToolUse",
        "tool_name": "Bash",
        "tool_input": { "command": "ns start-shift --plan bank-file --host codex" },
        "tool_response": { "output": said, "exit_code": 3 },
        "cwd": f.project.to_string_lossy(),
    })
    .to_string();
    let (reply, code) = hook(&f, "codex", "pulse", &payload);
    assert_eq!(code, 0, "{reply}");
    let parsed: serde_json::Value =
        serde_json::from_str(reply.trim()).unwrap_or_else(|e| panic!("{e}: {reply}"));
    assert_eq!(parsed["systemMessage"], CODEX_OWNER_OFFER, "{reply}");
    assert!(
        parsed["hookSpecificOutput"]["additionalContext"]
            .as_str()
            .is_some_and(|t| t.contains("Wait for")),
        "{reply}"
    );
    let (again, code) = start_shift(&f, &args, IN_CODEX);
    assert_eq!(code, 1, "{again}");
}

/// `--no-offer` with no offer before it, once Codex's hooks have run, stops for the offer instead of
/// starting.
#[test]
fn no_offer_before_the_owner_saw_it_stops_for_the_offer_on_codex() {
    let f = waiting_in_codex("fresh-codex-no-offer-early");
    let hello = typed(&f, THREAD, "hello");
    let (said, code) = hook(&f, "codex", "prompt-submit", &hello);
    assert_eq!(code, 0, "{said}");
    let stay = [&BANK_FILE[..], &["--host", "codex", "--no-offer"]].concat();
    let (said, code) = start_shift(&f, &stay, IN_CODEX);
    assert_eq!(code, 3, "{said}");
    assert!(
        f.project.join(".nightshift/plans/bank-file").exists(),
        "{said}"
    );
}

/// Without a hook having run, Codex keeps today's path: `--no-offer` starts the shift here.
#[test]
fn without_trusted_codex_hooks_no_offer_still_starts_here() {
    let f = waiting_in_codex("fresh-codex-untrusted-no-offer");
    let stay = [&BANK_FILE[..], &["--host", "codex", "--no-offer"]].concat();
    let (said, code) = start_shift(&f, &stay, IN_CODEX);
    assert_eq!(code, 0, "{said}");
    assert!(said.lines().any(|l| l == "ok shift bank-file"), "{said}");
}

/// Schedule prepares a waiting plan with `--for-later`, and that start makes no offer.
#[test]
fn for_later_prepares_the_plan_with_no_offer() {
    let f = waiting_in_codex("fresh-codex-for-later");
    let hello = typed(&f, THREAD, "hello");
    let (said, code) = hook(&f, "codex", "prompt-submit", &hello);
    assert_eq!(code, 0, "{said}");
    let later = [&BANK_FILE[..], &["--host", "codex", "--for-later"]].concat();
    let (said, code) = start_shift(&f, &later, IN_CODEX);
    assert_eq!(code, 0, "{said}");
    assert!(said.lines().any(|l| l == "ok shift bank-file"), "{said}");
    assert_eq!(size_lines(&said), Vec::<&str>::new(), "{said}");
}

/// A typed Start on Claude Code is not turned back: that host still leaves the offer to the model.
#[test]
fn a_typed_start_on_claude_is_not_turned_back() {
    let f = waiting("fresh-claude-typed-start", "");
    let (said, code) = hook(
        &f,
        "claude",
        "prompt-submit",
        &typed(&f, SESSION, "/nightshift:start bank-file"),
    );
    assert_eq!(code, 0, "{said}");
    assert!(
        !said.contains("\"decision\":\"block\""),
        "Claude Code leaves the offer to the model: {said}"
    );
}

/// A revived start in a big Codex conversation goes through, as today.
#[test]
fn a_revived_start_in_a_big_codex_conversation_makes_no_offer() {
    let f = waiting_in_codex("fresh-codex-revival");
    let hello = typed(&f, THREAD, "hello");
    let (said, code) = hook(&f, "codex", "prompt-submit", &hello);
    assert_eq!(code, 0, "{said}");
    let named = [
        ("NIGHTSHIFT_HOST", "codex"),
        ("CODEX_THREAD_ID", THREAD),
        ("NIGHTSHIFT_REVIVAL", "1"),
    ];
    let args = [&BANK_FILE[..], &["--host", "codex"]].concat();
    let (said, code) = start_shift(&f, &args, &named);
    assert_eq!(code, 0, "{said}");
    assert!(said.lines().any(|l| l == "ok shift bank-file"), "{said}");
}
