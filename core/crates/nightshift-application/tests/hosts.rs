//! Hosts, provider connections and models, exercised through the same operations the command line
//! and the app call, against CLIs that print known text. Every registered host is asked for what
//! it offers, and a host registered only here, with a subset of capabilities, must do what it
//! registered and refuse the rest without disturbing the others.
#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "a test prepares and reads the disk from outside the program"
)]
#![cfg(unix)]

use std::fmt::Write as _;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, Once};
use std::time::Duration;

use serde_json::{json, Value};

use nightshift_application::app::catalog::{Bridge, Sink};
use nightshift_application::app::chat::{Chat, ChatError, ChatPrompts};
use nightshift_application::app::connectors::{
    self, Agent, Control, Hooks, Launch, Pipes, Spawner,
};
use nightshift_application::app::schedules::{self, Launcher as _, Wanted};
use nightshift_application::app::{agents, plugin};
use nightshift_application::crew::tool_selection;
use nightshift_application::crew::worker;
use nightshift_application::host::accounts::Settings;
use nightshift_application::host::host_adapter::{HostAdapter, Places};
use nightshift_application::host::hosts::{self, Registration};
use nightshift_application::host_registry::{self, Capabilities, EffortSupport};
use nightshift_application::installed::installs::{self, Integration};
use nightshift_application::project::site::Site;
use nightshift_domain::agent_identity::Seat;
use nightshift_domain::attachment::Outgoing;
use nightshift_domain::chat::{Answer, Purpose};

#[path = "../../ns/tests/lists/mod.rs"]
mod lists;

/// The host registered by these tests alone. It holds conversations; it has no watchman, no
/// headless launch, no scheduled entry and no plugin commands. Its CLI switches two tool
/// families off; a list for it cannot leave out one of them, and it also needs a terminal that no
/// list names. It shows that it can select tools though it starts no worker.
const PROBE: &str = "probe-host";
const PROBE_DESCRIPTOR: &str = "NS_HOST=probe-host
NS_HOST_TITLE='Probe Host'
NS_HOST_BIN='probe-cli'
NS_HOST_VERSION_ARGS='--version'
NS_HOST_AUTH_ARGS='whoami'
NS_HOST_MODELS_ARGS='models'
NS_HOST_KEY_ENV='PROBE_API_KEY'
NS_HOST_PROVIDER='Probe Labs'
NS_HOST_CHAT_EFFORT='native'
NS_HOST_CHAT_COMPACT='/shrink'
NS_HOST_CHAT_FORK='turn'
NS_HOST_SKILL_DIRS='.probe/skills .probe/plugins/cache'
NS_HOST_CHAT_IMAGES='image/png'
NS_HOST_CHAT_IMAGE_BY='path'
NS_HOST_CHAT_FILES='path'
NS_HOST_PLUGIN_DIR='.probe/plugins'
NS_HOST_MANIFEST_DIR='.probe-plugin'
NS_HOST_TOOLS_NEEDED='terminal draw'
NS_HOST_TOOL_FAMILIES='browse draw'
NS_HOST_TOOL_OFF_browse='--no-browse'
NS_HOST_TOOL_OFF_draw='--no-draw'
";

struct ProbeAdapter;

impl HostAdapter for ProbeAdapter {
    fn name(&self) -> &'static str {
        PROBE
    }
    fn install_places(&self, at: &Settings) -> Places {
        probe_places(&at.home, PROBE)
    }
}

/// The one folder the probe host `name` installs a plugin into.
fn probe_places(home: &Path, name: &str) -> Places {
    let base = hosts::field(name, "PLUGIN_DIR").expect("its plugin folder");
    Places {
        candidates: vec![home.join(base).join("nightshift")],
        ..Places::default()
    }
}

/// A second host of these tests alone, so a conversation can sit on another host than the probe.
/// Its CLI takes no list of tools, yet its descriptor names a needed terminal. That breaks, on
/// purpose, the rule in `hosts/README.md` that such a host names none, so a test shows that the
/// code reports no missing tool for such a host, rather than leaning on empty data.
const PROBE_TWO: &str = "probe-two";
const PROBE_TWO_DESCRIPTOR: &str = "NS_HOST=probe-two
NS_HOST_TITLE='Probe Two'
NS_HOST_BIN='probe-two-cli'
NS_HOST_VERSION_ARGS='--version'
NS_HOST_AUTH_ARGS='whoami'
NS_HOST_MODELS_ARGS='models'
NS_HOST_KEY_ENV='PROBE_TWO_API_KEY'
NS_HOST_PROVIDER='Probe Labs'
NS_HOST_CHAT_EFFORT='native'
NS_HOST_CHAT_FILES='path'
NS_HOST_CHAT_SKILLS=1
NS_HOST_PLUGIN_DIR='.probe-two/plugins'
NS_HOST_MANIFEST_DIR='.probe-two-plugin'
NS_HOST_TOOLS_NEEDED='terminal'
";

struct ProbeTwoAdapter;

impl HostAdapter for ProbeTwoAdapter {
    fn name(&self) -> &'static str {
        PROBE_TWO
    }
    fn install_places(&self, at: &Settings) -> Places {
        probe_places(&at.home, PROBE_TWO)
    }
}

/// What the probe host's connector was last started with.
static PROBE_LAUNCHES: Mutex<Vec<Launch>> = Mutex::new(Vec::new());
/// Each start of the probe host's connector: the session's own address and the hooks it was
/// given, so a test can speak as that session's agent whatever other tests are doing.
static PROBE_STARTS: Mutex<Vec<(String, Arc<Hooks>)>> = Mutex::new(Vec::new());
/// What each session's agent was handed: its address, `send` or `redirect`, and the text.
static PROBE_RECEIVED: Mutex<Vec<(String, &'static str, String)>> = Mutex::new(Vec::new());
/// Whether the probe host's agents take a message into a running turn.
static PROBE_REDIRECTS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The hooks of every start of a session's agent, oldest first.
fn hooks_of(session: &str) -> Vec<Arc<Hooks>> {
    PROBE_STARTS
        .lock()
        .unwrap()
        .iter()
        .filter(|(address, _)| address.contains(session))
        .map(|(_, hooks)| Arc::clone(hooks))
        .collect()
}

/// What a session's agents were handed, in order.
fn received(session: &str) -> Vec<(&'static str, String)> {
    PROBE_RECEIVED
        .lock()
        .unwrap()
        .iter()
        .filter(|(address, _, _)| address.contains(session))
        .map(|(_, how, text)| (*how, text.clone()))
        .collect()
}

/// An agent that says nothing by itself and remembers what it was handed.
struct Quiet(String);

impl Agent for Quiet {
    fn send(&self, message: &Outgoing) {
        PROBE_RECEIVED
            .lock()
            .unwrap()
            .push((self.0.clone(), "send", message.words()));
    }
    fn redirects(&self) -> bool {
        PROBE_REDIRECTS.load(std::sync::atomic::Ordering::SeqCst)
    }
    fn redirect(&self, message: &Outgoing) {
        PROBE_RECEIVED
            .lock()
            .unwrap()
            .push((self.0.clone(), "redirect", message.words()));
    }
    fn stop(&self) {}
}

fn register_probe() {
    static ONCE: Once = Once::new();
    nightshift_application::connect(nightshift_infra::adapters());
    ONCE.call_once(|| {
        let chat = Arc::new(|_: &Spawner, launch: Launch, hooks: &Arc<Hooks>| {
            let address = launch.mcp_url.clone();
            PROBE_LAUNCHES.lock().unwrap().push(launch);
            PROBE_STARTS
                .lock()
                .unwrap()
                .push((address.clone(), Arc::clone(hooks)));
            Ok(Arc::new(Quiet(address)) as Arc<dyn Agent>)
        });
        host_registry::register(
            Registration {
                descriptor: PROBE_DESCRIPTOR,
                adapter: &ProbeAdapter,
            },
            Capabilities::default().with_chat(chat.clone()),
        )
        .expect("the probe host registers");
        host_registry::register(
            Registration {
                descriptor: PROBE_TWO_DESCRIPTOR,
                adapter: &ProbeTwoAdapter,
            },
            Capabilities::default().with_chat(chat),
        )
        .expect("the second probe host registers");
    });
}

/// One test at a time changes the environment the probes read.
static ENVIRONMENT: Mutex<()> = Mutex::new(());

/// A computer of its own: a home, a folder of CLIs first on the path, and a keychain in memory.
struct Computer {
    root: PathBuf,
    _held: MutexGuard<'static, ()>,
}

impl Computer {
    fn new(name: &str) -> Self {
        let held = ENVIRONMENT
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        register_probe();
        let root = std::env::temp_dir().join(format!("ns-hosts-{name}-{}", std::process::id()));
        if root.exists() {
            std::fs::remove_dir_all(&root).expect("an earlier folder is removed");
        }
        std::fs::create_dir_all(root.join("bin")).expect("the folders are made");
        std::fs::create_dir_all(root.join("home")).expect("the folders are made");
        std::env::set_var("HOME", root.join("home"));
        std::env::set_var(
            "PATH",
            format!("{}:/usr/bin:/bin", root.join("bin").display()),
        );
        std::env::set_var("NIGHTSHIFT_KEYCHAIN", "memory");
        std::env::set_var("NS_HOSTS_PROBE_SECONDS", "5");
        for name in [
            "XDG_CONFIG_HOME",
            "XDG_DATA_HOME",
            "NIGHTSHIFT_PLUGIN_ROOT",
            "CLAUDE_CONFIG_DIR",
            "CLAUDE_CODE_PLUGIN_CACHE_DIR",
            "CLAUDE_CODE_ENTRYPOINT",
            "CODEX_HOME",
        ] {
            std::env::remove_var(name);
        }
        for host in hosts::names() {
            for id in ["api-key", "work"] {
                agents::remove_key(host, id).expect("a key left by another test is removed");
            }
        }
        PROBE_LAUNCHES.lock().unwrap().clear();
        Self { root, _held: held }
    }

    fn home(&self) -> PathBuf {
        self.root.join("home")
    }

    /// The full path of the CLI `name` this computer installed.
    fn cli_path(&self, name: &str) -> String {
        self.root.join("bin").join(name).display().to_string()
    }

    /// Install a CLI that answers each first argument with the text beside it.
    fn cli(&self, name: &str, answers: &[(&str, &str)]) {
        let mut script = String::from("#!/bin/sh\ncase \"$1\" in\n");
        if matches!(name, "agent" | "cursor-agent")
            && !answers.iter().any(|(arg, _)| *arg == "--help")
        {
            script.push_str("  --help) echo 'Start the Cursor Agent' ;;\n");
        }
        for (arg, body) in answers {
            writeln!(script, "  {arg}) {body} ;;").expect("a String takes every write");
        }
        script.push_str("esac\n");
        let file = self.root.join("bin").join(name);
        std::fs::write(&file, script).expect("the CLI is written");
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755))
            .expect("the CLI is made executable");
    }

    fn install_all(&self) {
        self.cli(
            "claude",
            &[
                ("--version", "echo '2.1.3 (Claude Code)'"),
                ("auth", r#"echo '{"loggedIn": true}'"#),
                // Print mode answers the initialize request it reads, before any prompt.
                ("-p", CLAUDE_INITIALIZE_ANSWER),
            ],
        );
        self.cli(
            "codex",
            &[
                ("--version", "echo 'codex-cli 0.9.1'"),
                ("login", "echo 'Logged in using ChatGPT'"),
                (
                    "debug",
                    r#"echo '{"models":[{"slug":"gpt-listed","display_name":"GPT Listed","visibility":"list","context_window":272000,"supported_reasoning_levels":[{"effort":"low"},{"effort":"high"}]},{"slug":"gpt-hidden","visibility":"hide"}]}'"#,
                ),
            ],
        );
        self.cli(
            "agent",
            &[
                ("--version", "echo '2026.12.10'"),
                ("status", "echo 'Logged in as someone'"),
                (
                    "--list-models",
                    "printf 'auto - Auto (default)\\ngpt-5 - GPT 5\\n'",
                ),
            ],
        );
        self.cli(
            "agy",
            &[
                ("--version", "echo '1.5.20'"),
                ("models", "printf 'gemini-high\\tGemini (High)\\n'"),
            ],
        );
        self.cli(
            "probe-cli",
            &[
                ("--version", "echo 'probe 9.9.9'"),
                ("whoami", "echo 'Logged in as someone'"),
                (
                    "models",
                    "printf 'alpha - Alpha (default)\\nbeta - Beta\\n'",
                ),
            ],
        );
        self.cli(
            "probe-two-cli",
            &[
                ("--version", "echo 'probe-two 1.0.0'"),
                ("whoami", "echo 'Logged in as someone'"),
                ("models", "printf 'gamma - Gamma (default)\\n'"),
            ],
        );
    }

    /// A Nightshift copy at `root` for `manifest`'s host: skills alone, a launcher without a
    /// core, or a whole runtime.
    fn plugin_copy(root: &Path, manifest: &str, pieces: Pieces) {
        std::fs::create_dir_all(root.join("skills/nightshift")).expect("skills");
        std::fs::create_dir_all(root.join(manifest)).expect("a manifest folder");
        std::fs::write(
            root.join(manifest).join("plugin.json"),
            r#"{ "name": "nightshift", "version": "9.9.9" }"#,
        )
        .expect("a manifest");
        if pieces == Pieces::SkillsOnly {
            return;
        }
        std::fs::create_dir_all(root.join("runtime")).expect("a runtime folder");
        std::fs::write(root.join("runtime/ns"), "#!/bin/sh\n").expect("a launcher");
        std::fs::write(root.join("runtime/install-core"), "#!/bin/sh\n").expect("an installer");
        std::fs::write(root.join("runtime/core-locations"), "bin/ns\n").expect("a core list");
        if pieces == Pieces::Whole {
            std::fs::create_dir_all(root.join("bin")).expect("a core folder");
            std::fs::write(root.join("bin/ns"), "").expect("a core");
        }
    }
}

impl Drop for Computer {
    fn drop(&mut self) {
        if let Err(e) = std::fs::remove_dir_all(&self.root) {
            eprintln!("{} was not removed: {e}", self.root.display());
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Pieces {
    SkillsOnly,
    LauncherOnly,
    Whole,
}

/// A Claude Code that lists other models when its environment selects another provider.
const CLAUDE_INITIALIZE_ANSWER: &str = r#"read request
    if [ -n "$CLAUDE_CODE_USE_BEDROCK" ]; then
      echo '{"type":"control_response","response":{"subtype":"success","response":{"models":[{"value":"default","resolvedModel":"bedrock-opus"},{"value":"opus","resolvedModel":"bedrock-opus","displayName":"Opus on Bedrock"},{"value":"bedrock-only","resolvedModel":"bedrock-only"}],"account":{"apiProvider":"bedrock"}}}}'
    else
      echo '{"type":"control_response","response":{"subtype":"success","response":{"models":[{"value":"default","resolvedModel":"claude-opus-9"},{"value":"opus","resolvedModel":"claude-opus-9","displayName":"Opus 9","supportedEffortLevels":["low","high"]},{"value":"fable[1m]","resolvedModel":"claude-fable-9"},{"value":"bad id","resolvedModel":"x"}],"account":{"apiProvider":"firstParty"}}}}'
    fi
    cat >/dev/null"#;

fn models_of<'a>(agent: &'a Value, connection: &str) -> Vec<&'a Value> {
    agent["connections"]
        .as_array()
        .expect("connections")
        .iter()
        .find(|c| c["id"] == json!(connection))
        .and_then(|c| c["models"].as_array())
        .map_or_else(Vec::new, |m| m.iter().collect())
}

fn ids(models: &[&Value]) -> Vec<String> {
    models
        .iter()
        .map(|m| m["id"].as_str().unwrap_or_default().to_owned())
        .collect()
}

/// What a started agent was started with.
type Started = Arc<Mutex<Vec<(String, Vec<String>, Vec<(String, String)>)>>>;

/// An agent process that prints nothing and exits once its input closes.
struct Ended;

impl Control for Ended {
    fn terminate(&self) {}
    fn kill(&self) {}
    fn wait(&self) -> Option<i32> {
        Some(0)
    }
}

/// A spawner that records what it was asked to start, and starts an agent that only listens.
fn recording_spawner() -> (Spawner, Started) {
    let started: Started = Arc::new(Mutex::new(Vec::new()));
    let seen = Arc::clone(&started);
    let spawner: Spawner = Arc::new(move |command, args, _cwd, env| {
        seen.lock()
            .unwrap()
            .push((command.to_owned(), args.to_vec(), env.to_vec()));
        let (agent_out, printed) = std::io::pipe().map_err(|e| e.to_string())?;
        let (heard, agent_in) = std::io::pipe().map_err(|e| e.to_string())?;
        // What the agent prints ends when what it hears does.
        std::thread::spawn(move || {
            let mut heard = heard;
            let mut sink = std::io::sink();
            if let Err(e) = std::io::copy(&mut heard, &mut sink) {
                eprintln!("the fake agent's input was not read: {e}");
            }
            drop(printed);
        });
        Ok(Pipes {
            stdin: Box::new(agent_in),
            stdout: Box::new(agent_out),
            stderr: Box::new(std::io::empty()),
            control: Box::new(Ended),
        })
    });
    (spawner, started)
}

fn quiet_hooks() -> Arc<Hooks> {
    Arc::new(Hooks {
        event: Box::new(|_| {}),
        host_session: Box::new(|_| {}),
        gone: Box::new(|| {}),
        exit: Box::new(|_, _| {}),
        ask: Box::new(|_, _, _| Answer::Deny(String::new())),
    })
}

/// A session's MCP token, made at run time: a token written out reads as a real one to a scan.
fn mcp_token() -> String {
    ["mcp", "session", "s"].join("-")
}

fn launch_options(host: &str) -> Launch {
    Launch {
        command: hosts::field(host, "BIN").unwrap_or_default(),
        cwd: std::env::temp_dir(),
        own_folder: false,
        model: None,
        effort: None,
        resume: None,
        fork: None,
        mcp_url: "http://127.0.0.1:1/api/mcp/sessions/s".into(),
        token: mcp_token(),
        server: "nightshift".into(),
        permission_tool: "permission".into(),
        catalog_tools: Vec::new(),
        wait_ms: 1_000,
        instructions: String::new(),
        instructions_file: std::env::temp_dir().join(format!("ns-hosts-{host}-instructions.md")),
        env: Vec::new(),
        read_dirs: Vec::new(),
        unattended: None,
    }
}

struct NoScreens;

impl Sink for NoScreens {
    fn publish(&self, _: &Value) {}
    fn listeners(&self) -> usize {
        0
    }
}

fn chat_with(spawner: Spawner, computer: &Computer) -> Arc<Chat> {
    let sink: Arc<dyn Sink> = Arc::new(NoScreens);
    let bridge = Arc::new(Bridge::new(Arc::clone(&sink)));
    Chat::new(
        sink,
        bridge,
        spawner,
        computer.root.join("app"),
        "http://127.0.0.1:1".into(),
    )
}

fn flag_value(args: &[String], flag: &str) -> Option<String> {
    args.iter()
        .position(|a| a == flag)
        .and_then(|at| args.get(at + 1).cloned())
}

/// What starts a schedule's prompt over `computer`, with the person's skills kept there.
fn prompts(chat: &Arc<Chat>, computer: &Computer) -> ChatPrompts {
    ChatPrompts {
        chat: Arc::clone(chat),
        skills: Skills::new(computer.root.join("app")),
    }
}

/// A schedule as the app reads its record back.
fn schedule(kind: &str, extra: &str) -> nightshift_domain::scheduled::Schedule {
    let body = if kind == "plan" {
        "plan: tidy-up\n"
    } else {
        ""
    };
    let text = format!(
        "---\nid: ab12\nscope: person\nname: Morning\nkind: {kind}\ncadence: daily\ntime: 07:30\ncreated: 2026-12-01 07:00 (UTC+04:00)\n{body}{extra}---\n## Prompt\n\nCheck the open pull requests.\n"
    );
    nightshift_domain::scheduled::parse(&text, "ab12.md", None).expect("the record reads")
}

#[test]
fn every_registered_host_does_what_it_offers_and_refuses_the_rest() {
    let computer = Computer::new("offers");
    computer.install_all();
    let all = hosts::names();
    assert!(all.contains(&PROBE) && all.contains(&"claude"), "{all:?}");
    for host in all {
        let offers = host_registry::offers(host).expect("a registered host has offers");
        let agent = agents::agent(host).expect("every host answers");
        assert_eq!(
            agent["capabilities"]["toolSelection"],
            json!(tool_selection::selects(host)),
            "{host}"
        );
        assert_eq!(agent["installed"], json!(true), "{host}");
        assert!(agent["version"].is_string(), "{host}: {agent}");
        assert!(
            !models_of(&agent, "sign-in").is_empty(),
            "{host} lists the models its CLI printed: {agent}"
        );
        let (spawner, started) = recording_spawner();
        let launched = connectors::launch(host, &spawner, launch_options(host), &quiet_hooks());
        if offers.chat {
            launched
                .unwrap_or_else(|e| panic!("{host} offers chat and did not start: {e}"))
                .stop();
            // The probe hosts' agents start no process of their own.
            if host != PROBE && host != PROBE_TWO {
                let started = started.lock().unwrap();
                assert_eq!(
                    started.first().map(|s| s.0.clone()),
                    hosts::field(host, "BIN"),
                    "{host} starts the CLI its descriptor names"
                );
            }
        } else {
            assert!(launched.is_err(), "{host} offers no chat and started one");
        }
        let site = Site::open(&computer.root, None).expect("a site");
        let planned = worker::command(
            &site,
            &worker::Ask {
                host,
                scope: "host-default",
                project: &computer.root,
                plan: true,
                account: None,
                model: "",
                effort: "",
            },
        );
        let plan = Wanted {
            id: "ab12".into(),
            plan: Some("night".into()),
            host: Some(host.to_owned()),
            ..Wanted::default()
        };
        if offers.worker {
            let launch = planned.unwrap_or_else(|e| panic!("{host} offers a worker: {e:?}"));
            let bin = hosts::field(host, "BIN").unwrap_or_default();
            assert_eq!(
                launch.argv.first().cloned(),
                Some(computer.cli_path(&bin)),
                "{host}"
            );
            schedules::check(&plan).unwrap_or_else(|e| panic!("{host} can work a plan: {e}"));
        } else {
            let why = schedules::check(&plan).expect_err("no unattended worker is offered");
            assert!(why.contains("unattended"), "{host}: {why}");
        }
    }
    assert!(
        tool_selection::selects(PROBE),
        "the probe host names tool families"
    );
    assert!(
        !tool_selection::selects(PROBE_TWO),
        "the second probe host names none"
    );
}

#[test]
fn a_host_registered_alone_works_for_what_it_registered_and_nothing_else_breaks() {
    let computer = Computer::new("probe");
    computer.install_all();
    let agent = agents::agent(PROBE).expect("the probe host answers");
    assert_eq!(
        (
            &agent["title"],
            &agent["cli"],
            &agent["version"],
            &agent["signedIn"]
        ),
        (
            &json!("Probe Host"),
            &json!("probe-cli"),
            &json!("9.9.9"),
            &json!("yes")
        )
    );
    let listed = models_of(&agent, "sign-in");
    assert_eq!(ids(&listed), ["alpha", "beta"]);
    assert_eq!(
        (&listed[0]["default"], &listed[0]["label"]),
        (&json!(true), &json!("Alpha"))
    );
    let connections: Vec<(&str, &str)> = agent["connections"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| {
            (
                c["id"].as_str().unwrap(),
                c["provider"].as_str().unwrap_or("?"),
            )
        })
        .collect();
    assert_eq!(
        connections,
        [("sign-in", "Probe Labs"), ("api-key", "Probe Labs")]
    );
    assert_eq!(agent["capabilities"]["chat"], json!(true));
    assert_eq!(agent["capabilities"]["shift"], json!(false));
    assert_eq!(agent["capabilities"]["schedule"], json!(false));
    assert_eq!(agent["plugin"]["installable"], json!(false));

    // A conversation starts through the connector it registered, on the model and effort chosen.
    let (spawner, _) = recording_spawner();
    let chat = chat_with(spawner, &computer);
    let seat = Seat::parse("probe-host model beta effort high").expect("a seat");
    let session = chat
        .start(&seat, Purpose::Assistant, None)
        .expect("a session");
    chat.send(&session.id, "hello")
        .expect("the message is sent");
    let launches = PROBE_LAUNCHES.lock().unwrap().clone();
    let launch = launches.last().expect("the probe connector was started");
    assert_eq!(
        (
            launch.command.as_str(),
            launch.model.as_deref(),
            launch.effort.as_deref()
        ),
        (
            computer.cli_path("probe-cli").as_str(),
            Some("beta"),
            Some("high")
        )
    );

    // What it did not register stays unavailable, in words, and says what to do.
    let why = host_registry::worker_unavailable(PROBE).expect("no unattended worker");
    assert!(
        why.contains("Probe Host") && why.contains("unattended"),
        "{why}"
    );
    let refused = agents::install_plugin(PROBE, &Value::Null).expect_err("no plugin commands");
    assert!(
        format!("{refused:?}").contains("cannot install"),
        "{refused:?}"
    );
    let plan = Wanted {
        id: "ab12".into(),
        plan: Some("night".into()),
        host: Some(PROBE.into()),
        ..Wanted::default()
    };
    assert!(schedules::check(&plan).is_err());
    let prompt = Wanted { plan: None, ..plan };
    assert_eq!(
        schedules::check(&prompt).expect("a prompt runs on it").host,
        PROBE
    );

    // The shipped hosts are as they were.
    let claude = host_registry::offers("claude").expect("claude");
    assert!(claude.chat && claude.worker && claude.schedule);
    assert_eq!(claude.chat_effort, EffortSupport::Native);
    assert!(agents::agent("nobody").is_err());
}

/// The tool names a worker's list holds.
fn listed(names: &[&str]) -> Vec<String> {
    names.iter().map(|n| (*n).to_owned()).collect()
}

/// A descriptor's tool families, in the order it names them.
fn families(host: &str) -> Vec<String> {
    hosts::field(host, "TOOL_FAMILIES")
        .unwrap_or_default()
        .split_whitespace()
        .map(str::to_owned)
        .collect()
}

/// The tool families a codex list names, in the order the descriptor and the schema give them.
const CODEX_FAMILIES: [&str; 10] = [
    "web_search",
    "view_image",
    "subagents",
    "update_plan",
    "request_user_input",
    "apps",
    "image_generation",
    "goals",
    "sleep_tool",
    "tool_suggest",
];

#[test]
fn the_claude_host_selects_tools_and_needs_skill_and_its_shells() {
    assert!(tool_selection::selects("claude"));
    assert_eq!(
        tool_selection::needed("claude"),
        ["Skill", "Bash", "PowerShell"]
    );
    assert_eq!(
        tool_selection::missing("claude", &listed(&["Read", "Bash"])),
        ["Skill", "PowerShell"]
    );
    let whole = listed(&["Bash", "Read", "Edit", "Write", "Skill", "PowerShell"]);
    assert_eq!(tool_selection::missing("claude", &whole), [] as [String; 0]);
}

#[test]
fn the_codex_host_selects_tool_families_and_needs_its_shell() {
    assert!(tool_selection::selects("codex"));
    assert_eq!(tool_selection::needed("codex"), ["shell_tool"]);
    let all = families("codex");
    assert_eq!(all, CODEX_FAMILIES);
    for family in &all {
        let off = hosts::field("codex", &format!("TOOL_OFF_{family}")).unwrap_or_default();
        assert!(!off.is_empty(), "nothing switches the {family} family off");
    }
    // These four are features of the CLI, switched off by name, and the same on a resumed launch.
    for family in ["image_generation", "goals", "sleep_tool", "tool_suggest"] {
        assert_eq!(
            hosts::field("codex", &format!("TOOL_OFF_{family}")),
            Some(format!("--disable {family}"))
        );
        assert_eq!(
            hosts::field("codex", &format!("TOOL_OFF_ON_RESUME_{family}")),
            Some(String::new()),
            "{family}"
        );
    }
}

#[test]
fn no_codex_descriptor_field_switches_its_shell_off() {
    let all = families("codex");
    assert!(!all.iter().any(|f| f == "shell_tool"), "{all:?}");
    // Every field the descriptor sets, its commands among them, but the one that needs the shell.
    let names: Vec<&str> = include_str!("../../../../plugins/nightshift/hosts/codex.conf")
        .lines()
        .filter_map(|line| line.strip_prefix("NS_HOST_")?.split_once('='))
        .map(|(name, _)| name)
        .filter(|name| *name != "TOOLS_NEEDED")
        .collect();
    for family in &all {
        let off = format!("TOOL_OFF_{family}");
        assert!(names.contains(&off.as_str()), "{off} is not set: {names:?}");
    }
    assert!(names.contains(&"SCHEDULE_AGENT"), "{names:?}");
    for name in &names {
        let value = hosts::field("codex", name).expect("codex is registered");
        assert!(
            !value.contains("shell_tool"),
            "NS_HOST_{name} names the shell: {value}"
        );
    }
    assert_eq!(tool_selection::missing("codex", &[]), [] as [String; 0]);
}

#[test]
fn a_needed_tool_is_missing_only_when_the_list_can_name_it() {
    register_probe();
    assert_eq!(tool_selection::needed(PROBE), ["terminal", "draw"]);
    assert_eq!(tool_selection::missing(PROBE, &[]), ["draw"]);
    assert_eq!(
        tool_selection::missing(PROBE, &listed(&["browse"])),
        ["draw"]
    );
    assert_eq!(
        tool_selection::missing(PROBE, &listed(&["draw"])),
        [] as [String; 0]
    );
}

/// The rules `text` holds, read as the only rules file.
fn rules_of(text: &str) -> nightshift_application::rules::rules_loader::Rules {
    nightshift_application::rules::rules_loader::Rules {
        rows: nightshift_domain::rules::scan(text).expect("the rules read"),
    }
}

#[test]
fn a_selection_is_checked_by_its_hosts_descriptor_whatever_the_host() {
    register_probe();
    let on = rules_of(&format!(
        r#"{{"agents": {{"toolSelection": {{"{PROBE}": {{"enabled": true, "tools": ["browse", "paint"]}}, "{PROBE_TWO}": {{"enabled": true}}}}}}}}"#
    ));
    let short = tool_selection::Shortfall {
        host: PROBE.to_owned(),
        missing: listed(&["draw"]),
    };
    assert_eq!(
        tool_selection::flaws(&on),
        [
            tool_selection::Flaw::UnknownFamily {
                host: PROBE.to_owned(),
                name: "paint".to_owned()
            },
            tool_selection::Flaw::Short(short.clone()),
            tool_selection::Flaw::NotSelecting {
                host: PROBE_TWO.to_owned()
            },
        ]
    );
    assert_eq!(
        tool_selection::shortened(&rules_of("{}"), &on, &on),
        [short]
    );
    assert_eq!(
        tool_selection::shortened(&on, &on, &on),
        [] as [tool_selection::Shortfall; 0]
    );
}

#[test]
fn a_launch_keeps_a_needed_family_its_list_leaves_out_and_switches_the_other_off() {
    let computer = Computer::new("tools-added");
    let state = computer.root.join(".nightshift");
    std::fs::create_dir_all(&state).expect("the state folder");
    std::fs::write(state.join("state-version"), "5\n").expect("the state version");
    let rules = format!(
        r#"{{"agents": {{"toolSelection": {{"{PROBE}": {{"enabled": true, "tools": []}}}}}}}}"#
    );
    std::fs::write(state.join("rules.json"), rules).expect("the rules");
    let site = Site::open(&computer.root, None).expect("a site");
    let handed = tool_selection::launch_flags(&site, PROBE, "probe-cli", &[]);
    assert_eq!(handed, ["--no-browse"]);
}

#[test]
fn a_host_that_cannot_select_never_reports_a_missing_tool() {
    register_probe();
    assert!(!tool_selection::selects(PROBE_TWO));
    assert_eq!(tool_selection::needed(PROBE_TWO), ["terminal"]);
    assert_eq!(tool_selection::missing(PROBE_TWO, &[]), [] as [String; 0]);
    assert_eq!(
        tool_selection::missing(PROBE_TWO, &listed(&["browse"])),
        [] as [String; 0]
    );
}

/// A shipped host whose CLI takes no list of tools: its descriptor names no needed tool, as
/// `hosts/README.md` asks, and it offers no selection.
fn cannot_select(host: &str) {
    assert!(!tool_selection::selects(host), "{host}");
    assert!(tool_selection::needed(host).is_empty(), "{host}");
    assert!(tool_selection::missing(host, &[]).is_empty(), "{host}");
}

#[test]
fn the_cursor_host_cannot_select_tools() {
    cannot_select("cursor");
}

#[test]
fn the_antigravity_host_cannot_select_tools() {
    cannot_select("antigravity");
}

#[test]
fn the_codex_families_are_the_ones_the_schema_takes() {
    let schema: Value = serde_json::from_str(include_str!(
        "../../../../plugins/nightshift/config/nightshift-rules.schema.json"
    ))
    .expect("the schema is JSON");
    let codex =
        &schema["properties"]["agents"]["properties"]["toolSelection"]["properties"]["codex"];
    let taken: Vec<&str> = codex["properties"]["tools"]["items"]["enum"]
        .as_array()
        .expect("the codex list takes named families")
        .iter()
        .filter_map(Value::as_str)
        .collect();
    assert_eq!(taken, CODEX_FAMILIES);
    assert_eq!(families("codex"), taken);
}

#[test]
fn claude_lists_the_models_its_cli_reports_with_aliases_first() {
    let computer = Computer::new("claude-models");
    computer.install_all();
    let agent = agents::agent("claude").expect("claude answers");
    let listed = models_of(&agent, "sign-in");
    // The entry that stands for the CLI's default names no model; an id that is not one word is left out.
    assert_eq!(ids(&listed), ["opus", "fable[1m]"]);
    assert_eq!(listed[0]["default"], json!(true));
    assert_eq!(listed[0]["fullName"], json!("claude-opus-9"));
    assert_eq!(listed[0]["efforts"], json!(["low", "high"]));
    assert_eq!(agent["models"], json!(["opus", "fable[1m]"]));
    assert_eq!(agent["listsModels"], json!(true));
    // A model chosen there is the model the session's command line names.
    let (spawner, started) = recording_spawner();
    let chat = chat_with(spawner, &computer);
    let seat = Seat::parse("claude model fable[1m]").expect("a seat");
    let session = chat
        .start(&seat, Purpose::Assistant, None)
        .expect("a session");
    chat.send(&session.id, "hello").expect("sent");
    let started = started.lock().unwrap();
    let (command, args, _) = started.first().expect("claude was started");
    assert_eq!(command, &computer.cli_path("claude"));
    assert_eq!(flag_value(args, "--model").as_deref(), Some("fable[1m]"));
    assert_eq!(flag_value(args, "--effort"), None);
}

/// Claude Code's initialize answer, with `opus` resolving to `full` and `fable` listed or not.
fn claude_models_answer(full: &str, fable: bool) -> String {
    let fable = if fable {
        r#",{"value":"fable[1m]","resolvedModel":"claude-fable-9"}"#
    } else {
        ""
    };
    format!(
        r#"{{"type":"control_response","response":{{"subtype":"success","response":{{"models":[{{"value":"default","resolvedModel":"{full}"}},{{"value":"opus","resolvedModel":"{full}","displayName":"Opus"}}{fable}],"account":{{"apiProvider":"firstParty"}}}}}}}}"#
    )
}

/// A Claude Code whose model list, and how many times it was asked, the test can change.
fn counting_claude(computer: &Computer) {
    let lists = computer.root.join("claude-lists");
    let mode = computer.root.join("claude-mode");
    let raced = computer.root.join("claude-raced");
    computer.cli(
        "claude",
        &[
            ("--version", "echo '2.1.3 (Claude Code)'"),
            ("auth", r#"echo '{"loggedIn": true}'"#),
            (
                "-p",
                &format!(
                    r#"echo listed >> "{lists}"
    read request
    mode=$(cat "{mode}")
    old='{old}'
    new='{new}'
    dropped='{dropped}'
    case "$mode" in
      old) echo "$old" ;;
      new) echo "$new" ;;
      dropped) echo "$dropped" ;;
      race) if [ ! -f "{raced}" ]; then echo 1 > "{raced}"; echo "$old"; else echo "$new"; fi ;;
      *) echo "$new" ;;
    esac
    cat >/dev/null"#,
                    lists = lists.display(),
                    mode = mode.display(),
                    raced = raced.display(),
                    old = claude_models_answer("claude-opus-5-5", true),
                    new = claude_models_answer("claude-opus-5-6", true),
                    dropped = claude_models_answer("claude-opus-5-6", false),
                ),
            ),
        ],
    );
}

fn write_claude_account(computer: &Computer, account: &str) {
    std::fs::write(
        computer.home().join(".claude.json"),
        format!(r#"{{"oauthAccount":{{"accountUuid":"{account}","organizationUuid":"org"}}}}"#),
    )
    .expect("the account is written");
}

fn set_claude_mode(computer: &Computer, mode: &str) {
    std::fs::write(computer.root.join("claude-mode"), mode).expect("the mode is written");
    let raced = computer.root.join("claude-raced");
    if raced.exists() {
        std::fs::remove_file(raced).expect("an earlier race mark is removed");
    }
}

fn claude_list_calls(computer: &Computer) -> usize {
    std::fs::read_to_string(computer.root.join("claude-lists"))
        .map_or(0, |text| text.lines().count())
}

fn opus_full_name(agent: &Value) -> String {
    models_of(agent, "sign-in")
        .into_iter()
        .find(|model| model["id"] == json!("opus"))
        .and_then(|model| model["fullName"].as_str())
        .unwrap_or_default()
        .to_owned()
}

fn kept_claude_models(computer: &Computer) -> String {
    std::fs::read_to_string(
        computer
            .home()
            .join(".local/share/nightshift/agent-models/claude.json"),
    )
    .unwrap_or_default()
}

/// An ordinary first reading asks the CLI once, and a later reading uses the kept list.
#[test]
fn an_ordinary_first_reading_asks_the_cli_once() {
    let computer = Computer::new("claude-first-list");
    computer.install_all();
    counting_claude(&computer);
    write_claude_account(&computer, "account-a");
    set_claude_mode(&computer, "new");
    host_registry::forget_models();
    let first = agents::agent("claude").expect("claude answers");
    assert_eq!(opus_full_name(&first), "claude-opus-5-6");
    assert_eq!(
        claude_list_calls(&computer),
        1,
        "the first reading asks the CLI exactly once"
    );

    let again = agents::agent("claude").expect("claude answers from the kept list");
    assert_eq!(opus_full_name(&again), "claude-opus-5-6");
    assert_eq!(
        claude_list_calls(&computer),
        1,
        "ordinary reading keeps the list and does not ask the CLI again"
    );
}

/// After a sign-in to another account, the next reading asks the CLI again and keeps the new list,
/// including the file a command compares a model with. A later reading does not ask again.
#[test]
fn after_an_account_switch_a_listed_model_is_read_again_without_waiting() {
    let computer = Computer::new("claude-account-switch");
    computer.install_all();
    counting_claude(&computer);
    write_claude_account(&computer, "account-a");
    set_claude_mode(&computer, "old");
    host_registry::forget_models();
    let first = agents::agent("claude").expect("claude answers");
    assert_eq!(opus_full_name(&first), "claude-opus-5-5");
    assert_eq!(claude_list_calls(&computer), 1);

    write_claude_account(&computer, "account-b");
    set_claude_mode(&computer, "new");
    let switched = agents::agent("claude").expect("claude answers after the switch");
    assert_eq!(
        opus_full_name(&switched),
        "claude-opus-5-6",
        "the new account's list is read with no restart and no wait"
    );
    assert!(
        kept_claude_models(&computer).contains("claude-opus-5-6"),
        "the file a command compares with holds the new list"
    );
    assert_eq!(
        claude_list_calls(&computer),
        2,
        "the switch asks the CLI again, once"
    );

    let again = agents::agent("claude").expect("claude answers from the kept list");
    assert_eq!(opus_full_name(&again), "claude-opus-5-6");
    assert_eq!(
        claude_list_calls(&computer),
        2,
        "ordinary reading keeps the list and does not ask the CLI again"
    );
}

/// A kept list that does not name the chosen model is asked once more and corrected, including
/// the file a command compares a model with.
#[test]
fn a_kept_list_without_the_chosen_model_is_asked_once_more_and_corrected() {
    let computer = Computer::new("claude-confirm-stale");
    computer.install_all();
    counting_claude(&computer);
    write_claude_account(&computer, "account-a");
    set_claude_mode(&computer, "race");
    host_registry::forget_models();
    let first = agents::agent("claude").expect("claude answers");
    assert_eq!(
        opus_full_name(&first),
        "claude-opus-5-5",
        "the first answer can still be the old list"
    );
    assert_eq!(claude_list_calls(&computer), 1);

    let confirmed = agents::confirm_model("claude", &json!({ "model": "claude-opus-5-6" }))
        .expect("the missing model is confirmed");
    assert_eq!(
        opus_full_name(&confirmed),
        "claude-opus-5-6",
        "asking once more past the kept list corrects a first list that was old"
    );
    assert!(
        kept_claude_models(&computer).contains("claude-opus-5-6"),
        "the file a command compares with holds the new list"
    );
    assert_eq!(
        claude_list_calls(&computer),
        2,
        "a kept list without the model is asked once more"
    );

    let again = agents::confirm_model("claude", &json!({ "model": "claude-opus-5-6" }))
        .expect("the corrected list names the model");
    assert_eq!(opus_full_name(&again), "claude-opus-5-6");
    assert_eq!(
        claude_list_calls(&computer),
        2,
        "a list that already names the model is not asked again"
    );
}

/// A model the CLI really dropped is asked for once more, then later confirms and readings do not
/// ask the CLI again.
#[test]
fn a_model_the_cli_dropped_is_asked_once_more_then_kept() {
    let computer = Computer::new("claude-model-dropped");
    computer.install_all();
    counting_claude(&computer);
    write_claude_account(&computer, "account-a");
    set_claude_mode(&computer, "new");
    host_registry::forget_models();
    let first = agents::agent("claude").expect("claude answers");
    assert!(
        ids(&models_of(&first, "sign-in")).contains(&"fable[1m]".to_owned()),
        "{first}"
    );

    set_claude_mode(&computer, "dropped");
    host_registry::forget_models();
    let dropped = agents::agent("claude").expect("claude answers after the drop");
    assert!(
        !ids(&models_of(&dropped, "sign-in")).contains(&"fable[1m]".to_owned()),
        "a model the CLI no longer lists stays gone: {dropped}"
    );
    assert_eq!(claude_list_calls(&computer), 2);

    let confirmed = agents::confirm_model("claude", &json!({ "model": "fable[1m]" }))
        .expect("the missing model is confirmed");
    assert!(
        !ids(&models_of(&confirmed, "sign-in")).contains(&"fable[1m]".to_owned()),
        "a model the CLI no longer lists stays gone after the second question: {confirmed}"
    );
    assert_eq!(
        claude_list_calls(&computer),
        3,
        "a model missing from the kept list is asked for once more"
    );

    let again = agents::confirm_model("claude", &json!({ "model": "fable[1m]" }))
        .expect("the gone model is not asked for again");
    assert!(
        !ids(&models_of(&again, "sign-in")).contains(&"fable[1m]".to_owned()),
        "{again}"
    );
    let reading = agents::agent("claude").expect("claude answers from the kept list");
    assert!(
        !ids(&models_of(&reading, "sign-in")).contains(&"fable[1m]".to_owned()),
        "{reading}"
    );
    assert_eq!(
        claude_list_calls(&computer),
        3,
        "a model that is really gone does not make later calls ask the CLI again"
    );
}

#[test]
fn two_connections_on_one_host_keep_their_models_and_their_keys_apart() {
    let computer = Computer::new("connections");
    computer.install_all();
    let (anthropic_key, work_key) = ("sk-ant-first-secret", "work-second-secret");
    agents::put_connection(
        "claude",
        "work",
        &json!({ "provider": "Bedrock", "keyVariable": "WORK_TOKEN",
                 "environment": { "CLAUDE_CODE_USE_BEDROCK": "1" } }),
    )
    .expect("the connection is written");
    agents::put_model(
        "claude",
        "work",
        "opus",
        &json!({ "contextWindow": 200_000 }),
    )
    .expect("a window is written");
    agents::put_model("claude", "sign-in", "opus", &json!({ "alias": "Big" })).expect("an alias");
    agents::put_model("claude", "sign-in", "by-hand", &json!({})).expect("a model by hand");
    agents::save_key("claude", "api-key", anthropic_key).expect("the first key is saved");
    let agent = agents::save_key("claude", "work", work_key).expect("the second key is saved");

    // The same model name under two connections is two entries, each with its own facts.
    let (signed, work) = (models_of(&agent, "sign-in"), models_of(&agent, "work"));
    assert_eq!(ids(&signed), ["opus", "fable[1m]", "by-hand"]);
    assert_eq!(ids(&work), ["opus", "bedrock-only"]);
    assert_eq!(
        (&signed[0]["alias"], &signed[0]["contextWindow"]),
        (&json!("Big"), &Value::Null)
    );
    assert_eq!(
        (&work[0]["alias"], &work[0]["contextWindow"]),
        (&Value::Null, &json!(200_000))
    );
    // A model nobody discovered is listed as written, with nothing made up about it.
    assert_eq!(
        (
            &signed[2]["origin"],
            &signed[2]["contextWindow"],
            &signed[2]["efforts"]
        ),
        (&json!("configured"), &Value::Null, &json!([]))
    );
    let provider = |id: &str| {
        agent["connections"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["id"] == json!(id))
            .map(|c| c["provider"].clone())
    };
    assert_eq!(provider("work"), Some(json!("Bedrock")));
    assert_eq!(provider("sign-in"), Some(json!("Anthropic")));

    // Each launch carries its own connection's key and settings, and nothing of the other's.
    let env =
        |connection| agents::environment_for("claude", Some(connection)).expect("an environment");
    assert_eq!(env("sign-in"), Vec::<(String, String)>::new());
    assert_eq!(
        env("api-key"),
        [("ANTHROPIC_API_KEY".to_owned(), anthropic_key.to_owned())]
    );
    assert_eq!(
        env("work"),
        [
            ("CLAUDE_CODE_USE_BEDROCK".to_owned(), "1".to_owned()),
            ("WORK_TOKEN".to_owned(), work_key.to_owned())
        ]
    );
    let (spawner, started) = recording_spawner();
    let chat = chat_with(spawner, &computer);
    let seat = Seat::parse("claude/work model opus").expect("a seat");
    let session = chat
        .start(&seat, Purpose::Assistant, None)
        .expect("a session");
    chat.send(&session.id, "hello").expect("sent");
    let launched_env = started.lock().unwrap()[0].2.clone();
    assert!(launched_env.contains(&("WORK_TOKEN".to_owned(), work_key.to_owned())));
    assert!(!launched_env
        .iter()
        .any(|(name, value)| name == "ANTHROPIC_API_KEY" || value == anthropic_key));

    // No key is in what the app answers or in what it keeps on disk.
    let kept = std::fs::read_to_string(computer.home().join(".config/nightshift/agents.json"))
        .expect("the configuration is kept");
    for secret in [anthropic_key, work_key] {
        assert!(!agent.to_string().contains(secret) && !kept.contains(secret));
    }
    // The session is kept in the app's store; no file of the store holds the key.
    let beside = std::fs::read_dir(computer.root.join("app")).expect("the store's folder");
    for file in beside.map(|entry| entry.expect("a file").path()) {
        let Ok(bytes) = std::fs::read(&file) else {
            continue;
        };
        let held = String::from_utf8_lossy(&bytes);
        assert!(
            !held.contains(work_key) && !held.contains(anthropic_key),
            "{} holds a key",
            file.display()
        );
    }
    assert!(computer.root.join("app/app.db").is_file());
}

#[test]
fn a_seat_that_names_no_connection_runs_on_the_hosts_default_one() {
    let computer = Computer::new("default-connection");
    computer.install_all();
    let (anthropic_key, work_key) = ("sk-ant-first-secret", "work-second-secret");
    agents::put_connection("claude", "work", &json!({ "keyVariable": "WORK_TOKEN" }))
        .expect("the connection is written");
    agents::save_key("claude", "work", work_key).expect("saved");
    let agent = agents::save_key("claude", "api-key", anthropic_key).expect("saved");
    // A record from before connections were named runs on the host's default connection: the
    // saved API key, as it always did, until the person chooses another.
    assert_eq!(agent["defaultConnection"], json!("api-key"));
    assert_eq!(
        agents::environment_for("claude", None).expect("the default"),
        [("ANTHROPIC_API_KEY".to_owned(), anthropic_key.to_owned())]
    );
    let chosen = agents::set_default_connection("claude", Some("sign-in")).expect("chosen");
    assert_eq!(chosen["defaultConnection"], json!("sign-in"));
    assert_eq!(
        agents::environment_for("claude", None).expect("the default"),
        []
    );

    // A connection that names a key variable and has no key says so instead of starting bare.
    agents::remove_key("claude", "work").expect("removed");
    let why = agents::environment_for("claude", Some("work")).expect_err("no key");
    assert!(
        why.contains("WORK_TOKEN") && why.contains("Agents page"),
        "{why}"
    );
    let unknown =
        agents::environment_for("claude", Some("nowhere")).expect_err("no such connection");
    assert!(unknown.contains("sign-in, api-key, work"), "{unknown}");
}

#[test]
fn a_session_recorded_before_connections_were_named_still_opens_and_starts() {
    let computer = Computer::new("legacy-session");
    computer.install_all();
    let id = "0b0e6f3c-1111-4222-8333-444455556666";
    let sessions = computer.root.join("app/sessions");
    std::fs::create_dir_all(&sessions).expect("the sessions folder");
    std::fs::write(
        sessions.join(format!("{id}.json")),
        json!({ "summary": { "id": id, "host": "claude", "model": "opus", "purpose": "assistant",
                              "projectId": null, "title": "Old", "state": "idle",
                              "createdAt": "2026-11-01T08:00:00Z" },
                "hostSessionId": "host-123", "cwd": computer.home() })
        .to_string(),
    )
    .expect("an old record");
    let (spawner, started) = recording_spawner();
    let chat = chat_with(spawner, &computer);
    chat.load().expect("old records load");
    let old = chat.session(id).expect("the old session is listed");
    assert_eq!(
        (old.connection, old.effort, old.model.as_deref()),
        (None, None, Some("opus"))
    );
    chat.send(id, "hello again").expect("it starts");
    let started = started.lock().unwrap();
    let (_, args, env) = &started[0];
    assert_eq!(flag_value(args, "--resume").as_deref(), Some("host-123"));
    assert_eq!(flag_value(args, "--model").as_deref(), Some("opus"));
    assert!(!env.iter().any(|(name, _)| name == "ANTHROPIC_API_KEY"));
}

#[test]
fn a_scheduled_prompt_refuses_what_its_agent_asks_instead_of_waiting() {
    use nightshift_application::app::mcp::Door as _;
    let computer = Computer::new("schedule-unattended");
    computer.install_all();
    let (spawner, _started) = recording_spawner();
    let chat = chat_with(spawner, &computer);
    let shift = prompts(&chat, &computer)
        .start_prompt(&schedule("prompt", "host: claude\n"))
        .expect("the prompt starts");
    // No one is there to answer: the ask comes back refused at once, with what to do instead.
    let answered = std::thread::spawn({
        let door = chat.door(&shift.session_id);
        move || door.ask("Bash", &json!({ "command": "ls" }))
    });
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while !answered.is_finished() && std::time::Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(answered.is_finished(), "the ask waited for a person");
    let answer = answered
        .join()
        .expect("the ask answers")
        .expect("an answer");
    assert_eq!(answer["behavior"], "deny");
    assert!(
        answer["message"]
            .as_str()
            .unwrap_or_default()
            .contains("unattended"),
        "{answer}"
    );
    (shift.stop)();
}

#[test]
fn a_scheduled_prompt_works_in_its_project_as_a_conversation_of_its_own() {
    let computer = Computer::new("schedule-project");
    computer.install_all();
    // The project has a shift going; the prompt is not one more agent on it.
    let project = project_with_a_run(&computer);
    let path = nightshift_application::app::projects::by_id(&project)
        .expect("the list reads")
        .expect("the project is listed")
        .path;
    let (spawner, _started) = recording_spawner();
    let chat = chat_with(spawner, &computer);
    let mut record = schedule("prompt", "host: claude\n");
    record.project_path = Some(path.clone());
    let session = prompts(&chat, &computer)
        .start_prompt(&record)
        .expect("the prompt starts");
    let kept = chat.session(&session.session_id).expect("it is kept");
    assert_eq!(kept.project_id.as_deref(), Some(project.as_str()));
    assert_eq!(kept.shift_id, None);
    (session.stop)();

    // With no shift at all it starts the same.
    std::fs::remove_dir_all(std::path::Path::new(&path).join(".nightshift/shifts"))
        .expect("the shift is gone");
    let session = prompts(&chat, &computer)
        .start_prompt(&record)
        .expect("the prompt starts without a shift");
    (session.stop)();
}

#[test]
fn a_scheduled_prompt_is_told_where_a_skill_of_the_persons_library_is() {
    let computer = Computer::new("schedule-skill");
    computer.install_all();
    let (chat, _councils, _characters, skills) = skills_on(&computer);
    skills
        .create(&json!({
            "key": "weekly-report",
            "description": "Write the report.",
            "instructions": "Start with the numbers.",
        }))
        .expect("the skill is made");
    let asked = |skill: &str| {
        let session = prompts(&chat, &computer)
            .start_prompt(&schedule(
                "prompt",
                &format!("host: {PROBE}\nskill: {skill}\n"),
            ))
            .expect("the prompt starts");
        let (_, message) = received(&session.session_id)
            .into_iter()
            .next()
            .expect("the agent is sent the prompt");
        (session.stop)();
        message
    };
    let library = asked("weekly-report");
    assert!(library.contains("weekly-report/SKILL.md"), "{library}");
    // One the library does not hold may be the agent's own: it is named, with no file.
    let own = asked("organize-history");
    assert!(own.contains("Follow the organize-history skill."), "{own}");
}

#[test]
fn a_schedule_keeps_the_effort_it_was_saved_with_through_a_prompt_and_a_plan() {
    let computer = Computer::new("schedule-effort");
    computer.install_all();
    let launched = |record: &nightshift_domain::scheduled::Schedule| {
        let (spawner, started) = recording_spawner();
        let chat = chat_with(spawner, &computer);
        let shift = prompts(&chat, &computer)
            .start_prompt(record)
            .expect("the prompt starts");
        (shift.stop)();
        let started = started.lock().unwrap();
        started[0].1.clone()
    };
    // A prompt: the effort and the model reach the agent's command line as they were saved.
    let both = launched(&schedule(
        "prompt",
        "host: claude\nmodel: opus\neffort: high\n",
    ));
    assert_eq!(
        (
            flag_value(&both, "--model").as_deref(),
            flag_value(&both, "--effort").as_deref()
        ),
        (Some("opus"), Some("high"))
    );
    let no_effort = launched(&schedule("prompt", "host: claude\nmodel: opus\n"));
    assert_eq!(
        (
            flag_value(&no_effort, "--model").as_deref(),
            flag_value(&no_effort, "--effort")
        ),
        (Some("opus"), None)
    );
    let effort_alone = launched(&schedule("prompt", "host: claude\neffort: high\n"));
    assert_eq!(
        (
            flag_value(&effort_alone, "--model"),
            flag_value(&effort_alone, "--effort").as_deref()
        ),
        (None, Some("high"))
    );
}

#[test]
fn a_scheduled_plan_carries_its_model_and_effort_in_the_hosts_own_spelling() {
    let computer = Computer::new("schedule-plan");
    computer.install_all();
    let site = Site::open(&computer.root, None).expect("a site");
    let planned = |extra: &str| {
        let seat =
            schedules::check(&Wanted::of(&schedule("plan", extra))).expect("the plan can run");
        worker::command(
            &site,
            &worker::Ask {
                host: &seat.host,
                scope: "host-default",
                project: &computer.root,
                plan: true,
                account: None,
                model: seat.model.as_deref().unwrap_or_default(),
                effort: seat.effort.as_deref().unwrap_or_default(),
            },
        )
        .expect("a command line")
        .argv
    };
    let claude = planned("host: claude\nmodel: opus\neffort: high\n");
    assert_eq!(
        (
            flag_value(&claude, "--model").as_deref(),
            flag_value(&claude, "--effort").as_deref()
        ),
        (Some("opus"), Some("high"))
    );
    let codex = planned("host: codex\nmodel: gpt-listed\neffort: high\n");
    assert_eq!(flag_value(&codex, "-m").as_deref(), Some("gpt-listed"));
    // Codex carries more than one `-c` (the scheduled agent's own
    // approval_policy comes first), so look for the effort pair itself.
    let carries = |args: &[String], value: &str| {
        args.windows(2)
            .any(|pair| pair[0] == "-c" && pair[1] == value)
    };
    assert!(carries(&codex, "model_reasoning_effort=high"));
    let codex_effort_alone = planned("host: codex\neffort: low\n");
    assert_eq!(flag_value(&codex_effort_alone, "-m"), None);
    assert!(carries(&codex_effort_alone, "model_reasoning_effort=low"));
    let cursor = planned("host: cursor\nmodel: gpt-5\neffort: high\n");
    assert_eq!(
        flag_value(&cursor, "--model").as_deref(),
        Some("gpt-5-high")
    );

    // A destination that cannot apply the effort says why before the schedule is saved or run.
    let cursor_alone = schedules::check(&Wanted::of(&schedule(
        "plan",
        "host: cursor\neffort: high\n",
    )))
    .expect_err("cursor carries an effort in its model id");
    assert!(cursor_alone.contains("needs a model"), "{cursor_alone}");
    let antigravity = schedules::check(&Wanted::of(&schedule(
        "prompt",
        "host: antigravity\nmodel: gemini-high\neffort: high\n",
    )))
    .expect_err("a conversation with Antigravity takes no separate effort");
    assert!(antigravity.contains("takes no effort"), "{antigravity}");
    let refused = host_registry::chat_choice("cursor", Some("gpt-5"), Some("high"))
        .expect_err("a conversation with Cursor takes no effort");
    assert!(refused.contains("takes no effort"), "{refused}");
}

#[test]
fn a_schedule_that_names_no_agent_runs_on_the_configured_default_or_the_agent_installed() {
    let computer = Computer::new("schedule-default");
    // Only Cursor's CLI is on this computer.
    computer.cli("agent", &[("--version", "echo '2026.12.10'")]);
    let unnamed = |plan: bool, effort: Option<&str>| Wanted {
        id: "ab12".into(),
        plan: plan.then(|| "night".to_owned()),
        project: None,
        host: None,
        model: None,
        effort: effort.map(str::to_owned),
    };
    assert_eq!(
        schedules::seat_of(&unnamed(false, None))
            .expect("a prompt")
            .host,
        "cursor"
    );
    assert_eq!(
        schedules::seat_of(&unnamed(true, None))
            .expect("a plan")
            .host,
        "cursor"
    );

    // A configured default is used as written, and the schedule's own choices stay on top of it.
    agents::set_schedule_default(Some("codex/api-key model gpt-listed effort low")).expect("set");
    let seat = schedules::seat_of(&unnamed(true, None)).expect("the default");
    assert_eq!(seat.text(), "codex/api-key model gpt-listed effort low");
    let seat = schedules::seat_of(&unnamed(true, Some("high"))).expect("the default");
    assert_eq!(seat.text(), "codex/api-key model gpt-listed effort high");
    assert!(agents::set_schedule_default(Some("nobody")).is_err());
    let refused = agents::set_schedule_default(Some("codex/elsewhere")).expect_err("no such one");
    let why = format!("{refused:?}");
    assert!(why.contains("sign-in") && why.contains("api-key"), "{why}");

    // With nothing configured and no agent installed, the shift says what to do.
    agents::set_schedule_default(None).expect("cleared");
    std::fs::remove_file(computer.root.join("bin/agent")).expect("the CLI is removed");
    let why = schedules::seat_of(&unnamed(false, None)).expect_err("no agent");
    assert!(why.contains("schedule default"), "{why}");
}

#[test]
fn each_host_reports_its_cli_its_runtime_and_its_hooks_on_their_own() {
    let computer = Computer::new("installs");
    computer.install_all();
    let home = computer.home();
    let state = |host: &str| agents::agent(host).expect("the host answers")["plugin"].clone();

    // Nothing installed anywhere: every CLI is still installed, and the app says it has no runtime.
    for host in ["claude", "codex"] {
        let agent = agents::agent(host).expect("answers");
        assert_eq!(
            (&agent["installed"], &agent["plugin"]["state"]),
            (&json!(true), &json!("absent"))
        );
    }
    assert_eq!(plugin::runtime(), plugin::Runtime::Missing);
    assert_eq!(agents::overview()["runtime"]["state"], json!("missing"));

    // Cursor keeps no record its CLI can list: with no plugin folders nothing is known, and the
    // screen is told how a person checks.
    let cursor = state("cursor");
    assert_eq!(
        (&cursor["state"], &cursor["hooks"]),
        (&json!("unknown"), &json!("unknown"))
    );
    assert!(
        cursor["verify"]
            .as_str()
            .is_some_and(|v| v.contains("Plugins")),
        "{cursor}"
    );
    std::fs::create_dir_all(home.join(".cursor/plugins/cache")).expect("a cache");
    assert_eq!(state("cursor")["state"], json!("absent"));
    let cursor_copy = home.join(".cursor/plugins/cache/market/nightshift");
    Computer::plugin_copy(&cursor_copy, ".cursor-plugin", Pieces::Whole);
    let cursor = state("cursor");
    assert_eq!(
        (&cursor["state"], &cursor["version"]),
        (&json!("installed"), &json!("9.9.9"))
    );
    // A copy in Cursor's cache says nothing about whether Cursor runs its hooks.
    assert_eq!(cursor["hooks"], json!("unknown"));
    // A hook this version answered, in whatever folder, says Cursor runs them.
    std::fs::create_dir_all(home.join(".config/nightshift")).expect("the person's folder");
    let ran = |version: &str| {
        std::fs::write(
            home.join(".config/nightshift/hooks-seen"),
            format!("cursor\t{version}\n"),
        )
        .expect("a hook ran");
    };
    ran("9.9.8");
    assert_eq!(state("cursor")["hooks"], json!("unknown"));
    ran("9.9.9");
    assert_eq!(state("cursor")["hooks"], json!("on"));
    std::fs::remove_dir_all(&cursor_copy).expect("removed");
    assert_eq!(state("cursor")["state"], json!("absent"));
}

#[test]
fn a_copy_that_cannot_run_is_told_apart_from_no_copy_and_from_skills_alone() {
    let computer = Computer::new("runtime-states");
    computer.install_all();
    let home = computer.home();
    let state = |host: &str| agents::agent(host).expect("the host answers")["plugin"].clone();
    let claude_copy = home.join(".claude/plugins/cache/nightshift/nightshift/9.9.9");
    std::fs::create_dir_all(home.join(".claude/plugins")).expect("the plugins folder");
    std::fs::write(
        home.join(".claude/plugins/installed_plugins.json"),
        json!({ "plugins": { "nightshift@nightshift": [{ "installPath": claude_copy }] } })
            .to_string(),
    )
    .expect("the record");
    Computer::plugin_copy(&claude_copy, ".claude-plugin", Pieces::SkillsOnly);
    let skills = state("claude");
    assert_eq!(
        (&skills["state"], &skills["installed"], &skills["hooks"]),
        (&json!("skills-only"), &json!(false), &json!("off"))
    );
    Computer::plugin_copy(&claude_copy, ".claude-plugin", Pieces::LauncherOnly);
    let broken = state("claude");
    assert_eq!(broken["state"], json!("unusable"));
    assert!(
        broken["detail"]
            .as_str()
            .is_some_and(|d| d.contains("npx nightshift-agents@9.9.9")),
        "{broken}"
    );
    assert!(matches!(
        plugin::runtime(),
        plugin::Runtime::Unusable { .. }
    ));
    // The CLI is installed whatever its copy of Nightshift is.
    assert_eq!(
        agents::agent("claude").expect("answers")["installed"],
        json!(true)
    );
    Computer::plugin_copy(&claude_copy, ".claude-plugin", Pieces::Whole);
    let whole = state("claude");
    assert_eq!(
        (&whole["state"], &whole["hooks"]),
        (&json!("installed"), &json!("on"))
    );
    assert!(matches!(
        installs::integration("claude"),
        Integration::Installed { .. }
    ));
    assert!(
        matches!(plugin::runtime(), plugin::Runtime::Usable(found) if found.source == plugin::Source::Host("claude"))
    );
    std::fs::create_dir_all(home.join(".claude")).expect("the settings folder");
    std::fs::write(
        home.join(".claude/settings.json"),
        r#"{ "enabledPlugins": { "nightshift@nightshift": false } }"#,
    )
    .expect("settings");
    assert_eq!(state("claude")["hooks"], json!("off"));
}

#[test]
fn hooks_count_only_for_the_copy_and_the_host_that_recorded_them() {
    let computer = Computer::new("hooks");
    computer.install_all();
    let home = computer.home();
    let state = |host: &str| agents::agent(host).expect("the host answers")["plugin"].clone();
    let claude_copy = home.join(".claude/plugins/cache/nightshift/nightshift/9.9.9");
    std::fs::create_dir_all(home.join(".claude/plugins")).expect("the plugins folder");
    std::fs::write(
        home.join(".claude/plugins/installed_plugins.json"),
        json!({ "plugins": { "nightshift@nightshift": [{ "installPath": claude_copy }] } })
            .to_string(),
    )
    .expect("the record");
    Computer::plugin_copy(&claude_copy, ".claude-plugin", Pieces::Whole);
    assert_eq!(state("claude")["hooks"], json!("on"));
    // Another host's copy establishes nothing for Codex.
    let codex = state("codex");
    assert_eq!(
        (&codex["state"], &codex["hooks"]),
        (&json!("absent"), &json!("off"))
    );
    // Codex: a copy from one marketplace, and hooks trusted only for another, are not active hooks.
    let codex_copy = home.join(".codex/plugins/cache/market-a/nightshift/9.9.9");
    Computer::plugin_copy(&codex_copy, ".codex-plugin", Pieces::Whole);
    let config = home.join(".codex/config.toml");
    std::fs::write(
        &config,
        "[plugins.\"nightshift@market-a\"]\nenabled = true\n\n[hooks.state.\"nightshift@market-b:hooks/codex/hooks.json:stop:0:0\"]\ntrusted_hash = \"x\"\n",
    )
    .expect("config");
    let codex = state("codex");
    assert_eq!(
        (&codex["state"], &codex["hooks"]),
        (&json!("installed"), &json!("unknown"))
    );
    assert!(
        codex["hooksHint"]
            .as_str()
            .is_some_and(|h| h.contains("/hooks")),
        "{codex}"
    );
    std::fs::write(
        &config,
        "[plugins.\"nightshift@market-a\"]\nenabled = true\n\n[hooks.state.\"nightshift@market-a:hooks/codex/hooks.json:stop:0:0\"]\ntrusted_hash = \"x\"\n",
    )
    .expect("config");
    assert_eq!(state("codex")["hooks"], json!("on"));
    // Codex keeps the fingerprint of the folder it trusted, and asks again once the folder changed.
    std::fs::write(
        &config,
        "[plugins.\"nightshift@market-a\"]\nenabled = true\n\n[hooks.state.\"nightshift@market-a:hooks/codex/hooks.json:stop:0:0\"]\ntrusted_hash = \"x\"\ntrusted_content_hash = \"sha256:an-earlier-version\"\n",
    )
    .expect("config");
    assert_eq!(state("codex")["hooks"], json!("unknown"));

    // An explicit root is the person's choice, and the only one looked at.
    std::env::set_var("NIGHTSHIFT_PLUGIN_ROOT", computer.root.join("nowhere"));
    assert!(matches!(
        plugin::runtime(),
        plugin::Runtime::Unusable {
            source: plugin::Source::Environment,
            ..
        }
    ));
    std::env::remove_var("NIGHTSHIFT_PLUGIN_ROOT");
}

#[test]
fn a_host_with_no_hooks_is_broken_with_its_fix_and_the_fix_clears_it() {
    use nightshift_application::shift::doctor::{host_hooks, Level};
    let computer = Computer::new("health-hooks");
    let home = computer.home();
    let copy = home.join(".claude/plugins/cache/nightshift/nightshift/9.9.9");
    // Claude Code's own install command puts a whole copy where it keeps its plugins, and
    // records it, as the real CLI does.
    let record = json!({ "plugins": { "nightshift@nightshift": [{ "installPath": copy }] } });
    let installs = format!(
        "mkdir -p {c}/skills/nightshift {c}/.claude-plugin {c}/runtime {c}/bin {h}/.claude/plugins; \
         printf '%s' '{{\"name\":\"nightshift\",\"version\":\"9.9.9\"}}' > {c}/.claude-plugin/plugin.json; \
         printf '#!/bin/sh\\n' > {c}/runtime/ns; printf '#!/bin/sh\\n' > {c}/runtime/install-core; \
         printf 'bin/ns\\n' > {c}/runtime/core-locations; : > {c}/bin/ns; \
         printf '%s' '{record}' > {h}/.claude/plugins/installed_plugins.json",
        c = copy.display(),
        h = home.display(),
    );
    computer.cli(
        "claude",
        &[
            ("--version", "echo '2.1.3 (Claude Code)'"),
            ("plugin", &installs),
        ],
    );
    std::fs::create_dir_all(home.join(".claude/plugins")).expect("the plugins folder");
    std::fs::write(
        home.join(".claude/plugins/installed_plugins.json"),
        json!({ "plugins": {} }).to_string(),
    )
    .expect("an empty record");
    let claude = || {
        host_hooks()
            .into_iter()
            .find(|f| f.text.starts_with("Claude Code"))
            .expect("Claude Code's CLI is on this computer")
    };
    let before = claude();
    assert_eq!(before.level, Level::Broken, "{before:?}");
    assert_eq!(before.area, "hooks");
    assert!(
        before.text.contains("has no Nightshift plugin installed"),
        "{before:?}"
    );
    let fix = before.fix.expect("an ns command makes the fix");
    assert_eq!(fix, ["repair", "hooks", "--host", "claude"]);
    assert!(
        before
            .action
            .is_some_and(|a| a.contains("repair hooks --host claude")),
        "the action names the command"
    );
    // The fix is that command, run as the terminal, the model or the Health page would.
    assert_eq!(nightshift_application::run(&fix[0], &fix[1..]), Some(0));
    let after = claude();
    assert_eq!(after.level, Level::Works, "{after:?}");
    assert!(after.fix.is_none() && after.action.is_none(), "{after:?}");
    // A host whose CLI is not on this computer is not reported at all.
    assert!(!host_hooks().iter().any(|f| f.text.starts_with("Codex")));
}

#[test]
fn a_probe_that_fails_leaves_the_other_hosts_answering() {
    let computer = Computer::new("failed-probe");
    computer.install_all();
    // Codex's CLI hangs on every probe; the probe's own limit ends it.
    std::env::set_var("NS_HOSTS_PROBE_SECONDS", "1");
    computer.cli("codex", &[("*", "sleep 30")]);
    let started = std::time::Instant::now();
    let codex = agents::agent("codex").expect("codex still answers");
    assert!(started.elapsed() < Duration::from_secs(20));
    assert_eq!(
        (&codex["installed"], &codex["version"], &codex["signedIn"]),
        (&json!(true), &Value::Null, &json!("unknown"))
    );
    assert_eq!(ids(&models_of(&codex, "sign-in")), [] as [String; 0]);
    let claude = agents::agent("claude").expect("claude answers");
    assert_eq!(ids(&models_of(&claude, "sign-in")), ["opus", "fable[1m]"]);
    // A host with no CLI on this computer is not installed, and can still be configured.
    std::fs::remove_file(computer.root.join("bin/agy")).expect("removed");
    let added = agents::put_model(
        "antigravity",
        "sign-in",
        "by-hand",
        &json!({ "alias": "Mine" }),
    )
    .expect("a model is written for a host that is not installed");
    assert_eq!(added["installed"], json!(false));
    assert_eq!(ids(&models_of(&added, "sign-in")), ["by-hand"]);
}

/// The kinds of a conversation's kept events with the turn each belongs to.
fn kept(chat: &Chat, id: &str) -> Vec<(i64, String)> {
    chat.detail(id).expect("the session reads")["events"]
        .as_array()
        .expect("its events")
        .iter()
        .map(|e| {
            (
                e["turn"].as_i64().expect("a turn"),
                e["event"]["kind"].as_str().expect("a kind").to_owned(),
            )
        })
        .collect()
}

#[test]
fn a_late_event_from_an_agent_that_ended_cannot_finish_a_later_turn() {
    use nightshift_domain::chat::Event;
    let computer = Computer::new("late");
    computer.install_all();
    let (spawner, _) = recording_spawner();
    let chat = chat_with(spawner, &computer);
    let seat = Seat::parse("probe-host").expect("a seat");
    let session = chat
        .start(&seat, Purpose::Assistant, None)
        .expect("a session");
    chat.send(&session.id, "one").expect("the message is sent");
    let first = Arc::clone(&hooks_of(&session.id)[0]);
    (first.event)(Event::TextDelta("Half an ".into()));
    (first.event)(Event::TextDelta("answ".into()));
    assert_eq!(
        chat.detail(&session.id).expect("the session reads")["partial"],
        "Half an answ"
    );
    // The agent dies in the middle of the turn: the reply so far is kept and the turn is closed.
    (first.exit)(Some(3), "killed".into());
    assert_eq!(
        kept(&chat, &session.id),
        [(1, "message"), (1, "error"), (1, "interrupted")]
            .map(|(turn, kind)| (turn, kind.to_owned()))
    );

    chat.send(&session.id, "two").expect("the message is sent");
    let second = Arc::clone(&hooks_of(&session.id)[1]);
    // What the dead agent still had to say arrives now. It belongs to no turn.
    (first.event)(Event::Message {
        assistant: true,
        text: "a reply nobody is waiting for".into(),
    });
    (first.event)(Event::TurnEnd {
        is_error: false,
        text: String::new(),
    });
    (first.exit)(Some(3), "again".into());
    assert_eq!(
        kept(&chat, &session.id).last(),
        Some(&(2, "message".to_owned()))
    );

    // The agent in hand thinks in pieces, answers, and ends its own turn, once.
    (second.event)(Event::ThinkingDelta("First ".into()));
    (second.event)(Event::ThinkingDelta("this.".into()));
    (second.event)(Event::Message {
        assistant: true,
        text: "Done.".into(),
    });
    (second.event)(Event::TurnEnd {
        is_error: false,
        text: String::new(),
    });
    let all = kept(&chat, &session.id);
    assert_eq!(
        all[3..],
        [
            (2, "message"),
            (2, "thinking"),
            (2, "message"),
            (2, "turn-end")
        ]
        .map(|(turn, kind)| (turn, kind.to_owned()))
    );
    let detail = chat.detail(&session.id).expect("the session reads");
    assert_eq!(detail["events"][4]["event"]["text"], "First this.");
    // Every event has its own number, in order, and a new start of the app carries on from it.
    let numbers: Vec<i64> = detail["events"]
        .as_array()
        .expect("its events")
        .iter()
        .map(|e| e["seq"].as_i64().expect("a number"))
        .collect();
    assert!(
        numbers.windows(2).all(|pair| pair[0] < pair[1]),
        "{numbers:?}"
    );
    let (again_spawner, _) = recording_spawner();
    let again = chat_with(again_spawner, &computer);
    again.load().expect("the sessions load");
    let reloaded = again.detail(&session.id).expect("the session reads");
    assert_eq!(reloaded["events"], detail["events"]);
    assert_eq!(reloaded["lastSeq"], *numbers.last().expect("a last number"));
    assert_eq!(reloaded["turn"], 2);
}

/// The context reports a session keeps, as its page reads them.
fn reports(chat: &Chat, id: &str) -> Vec<Value> {
    chat.detail(id).expect("the session reads")["events"]
        .as_array()
        .expect("its events")
        .iter()
        .map(|e| e["event"].clone())
        .filter(|e| e["kind"] == "context")
        .collect()
}

#[test]
fn the_room_a_turn_took_is_kept_once_when_it_ends() {
    use nightshift_domain::chat::{ContextReport, Event};
    let computer = Computer::new("context-kept");
    computer.install_all();
    let (spawner, _) = recording_spawner();
    let chat = chat_with(spawner, &computer);
    let id = probe_session(&chat);
    chat.say(&id, "one").expect("it is sent");
    let agent = Arc::clone(&hooks_of(&id)[0]);
    let report = |used: u64, window: Option<u64>, settled: bool| Event::Context {
        report: ContextReport {
            used: Some(used),
            window,
            model: None,
            parts: vec![("session-total", used * 2)],
        },
        settled,
    };
    // A host that reports while it works: each report passes by, and the last is kept at the end.
    (agent.event)(report(10_000, Some(200_000), false));
    (agent.event)(report(50_000, None, false));
    assert_eq!(reports(&chat, &id), Vec::<Value>::new());
    turn_ends(&agent);
    assert_eq!(
        reports(&chat, &id),
        [
            json!({ "kind": "context", "settled": true, "used": 50_000, "window": 200_000, "model": null, "parts": { "session-total": 100_000 } })
        ]
    );
    let order: Vec<String> = kept(&chat, &id).into_iter().map(|(_, kind)| kind).collect();
    assert_eq!(order, ["message", "context", "turn-end"]);

    // A host that reports once, with its turn's result: kept as given, and not a second time.
    chat.say(&id, "two").expect("it is sent");
    (agent.event)(report(60_000, None, true));
    turn_ends(&agent);
    let all = reports(&chat, &id);
    assert_eq!(all.len(), 2, "{all:?}");
    // The window an earlier report gave is not said again by a report that leaves it out.
    assert_eq!(
        (&all[1]["used"], &all[1]["window"]),
        (&json!(60_000), &Value::Null)
    );
}

#[test]
fn compact_now_goes_as_the_hosts_own_message_at_once_or_in_the_line() {
    let computer = Computer::new("compact-now");
    computer.install_all();
    let (spawner, _) = recording_spawner();
    let chat = chat_with(spawner, &computer);
    let id = probe_session(&chat);
    // With nothing running, the host's message goes as a turn of its own.
    chat.compact(&id).expect("the host takes the request");
    assert_eq!(received(&id), [("send", "/shrink".to_owned())]);
    // While that turn runs, the next request waits in the line like any message.
    chat.compact(&id).expect("it waits");
    assert_eq!(
        waiting(&chat, &id),
        [("/shrink".to_owned(), "waiting".to_owned())]
    );
    turn_ends(&Arc::clone(&hooks_of(&id)[0]));
    assert_eq!(received(&id).len(), 2);
    assert!(matches!(
        chat.compact("no-such-session"),
        Err(ChatError::Unknown(_))
    ));
}

fn turn_ends(hooks: &Arc<Hooks>) {
    use nightshift_domain::chat::Event;
    (hooks.event)(Event::TurnEnd {
        is_error: false,
        text: String::new(),
    });
}

#[test]
fn an_agent_refused_for_its_sign_in_is_let_go_so_the_next_message_starts_a_new_one() {
    use nightshift_domain::chat::{Event, State};
    let computer = Computer::new("signed-out");
    computer.install_all();
    let (spawner, _) = recording_spawner();
    let chat = chat_with(spawner, &computer);
    let id = probe_session(&chat);
    chat.say(&id, "one").expect("the message is sent");
    assert!(chat.say(&id, "two").expect("the message waits"));
    let first = Arc::clone(&hooks_of(&id)[0]);
    // The sign-in runs out in the middle of a reply: what was already written stays.
    (first.event)(Event::TextDelta("The file has thr".into()));
    (first.event)(Event::SignInNeeded);
    assert!(
        kept_of(&chat, &id, "message")
            .iter()
            .any(|m| m["text"] == "The file has thr"),
        "the reply as far as it got is lost"
    );
    (first.event)(Event::TurnEnd {
        is_error: true,
        text: "session expired".into(),
    });
    // What waits would be refused the same way, so it stays the person's to send.
    assert_eq!(
        waiting(&chat, &id),
        [("two".to_owned(), "waiting".to_owned())]
    );
    assert_eq!(
        chat.session(&id).expect("the session reads").state,
        State::Idle
    );
    chat.say(&id, "one again").expect("the message is sent");
    assert_eq!(hooks_of(&id).len(), 2, "the old agent took the message");
}

#[test]
fn a_conversation_its_agent_no_longer_has_starts_over_with_what_was_said_and_the_waiting_message() {
    use nightshift_domain::chat::{Event, State};
    let computer = Computer::new("conversation-gone");
    computer.install_all();
    let (spawner, _) = recording_spawner();
    let chat = chat_with(spawner, &computer);
    let id = probe_session(&chat);
    chat.say(&id, "The word is marmalade.").expect("it is sent");
    let first = Arc::clone(&hooks_of(&id)[0]);
    (first.host_session)("host-1".into());
    (first.event)(Event::Message {
        assistant: true,
        text: "Noted.".into(),
    });
    turn_ends(&first);
    (first.exit)(None, String::new());

    chat.say(&id, "Which word?").expect("it is sent");
    let second = Arc::clone(&hooks_of(&id)[1]);
    (second.gone)();
    assert_eq!(hooks_of(&id).len(), 3, "no new conversation was started");
    let told: Vec<(Option<String>, String)> = PROBE_LAUNCHES
        .lock()
        .unwrap()
        .iter()
        .filter(|launch| launch.mcp_url.contains(&id))
        .map(|launch| (launch.resume.clone(), launch.instructions.clone()))
        .collect();
    assert_eq!(told[1].0.as_deref(), Some("host-1"));
    assert_eq!(told[2].0, None);
    assert!(told[2].1.contains("marmalade"), "{}", told[2].1);
    let handed = received(&id).last().expect("a message").1.clone();
    assert!(handed.ends_with("Which word?"), "{handed}");
    // What the old agent still says is nobody's, and the person sees one unbroken turn.
    (second.exit)(Some(1), "No conversation found".into());
    assert_eq!(
        chat.session(&id).expect("the session reads").state,
        State::Working
    );
    assert!(!kept(&chat, &id).iter().any(|(_, kind)| kind == "error"));
}

#[test]
fn an_agent_whose_reply_was_stopped_is_handed_it_with_the_next_message() {
    use nightshift_domain::chat::Event;
    let computer = Computer::new("stopped-turn");
    computer.install_all();
    let (spawner, _) = recording_spawner();
    let chat = chat_with(spawner, &computer);
    let id = probe_session(&chat);
    chat.say(&id, "Write a story.")
        .expect("the message is sent");
    let first = Arc::clone(&hooks_of(&id)[0]);
    (first.host_session)("host-1".into());
    (first.event)(Event::TextDelta("Half a st".into()));
    (first.exit)(None, String::new());
    chat.say(&id, "Go on.").expect("the message is sent");
    let handed = received(&id).last().expect("a message").1.clone();
    assert!(
        handed.contains("Write a story.") && handed.contains("Half a st"),
        "{handed}"
    );
    assert!(handed.ends_with("Go on."), "{handed}");
    // A reply the host handed over whole is in its own memory, and is not said again.
    let second = Arc::clone(&hooks_of(&id)[1]);
    (second.event)(Event::Message {
        assistant: true,
        text: "The rest".into(),
    });
    (second.exit)(None, String::new());
    chat.say(&id, "More.").expect("the message is sent");
    assert_eq!(received(&id).last().expect("a message").1, "More.");
}

/// The texts waiting in a session's line, with each one's state.
fn waiting(chat: &Chat, id: &str) -> Vec<(String, String)> {
    chat.line(id)
        .expect("the line reads")
        .messages
        .iter()
        .map(|m| (m.text.clone(), m.state.clone()))
        .collect()
}

fn probe_session(chat: &Chat) -> String {
    let seat = Seat::parse("probe-host").expect("a seat");
    chat.start(&seat, Purpose::Assistant, None)
        .expect("a session")
        .id
}

#[test]
fn an_agent_whose_conversations_load_no_skills_is_told_where_they_are() {
    let computer = Computer::new("skills-told");
    computer.install_all();
    for (host, manifest) in [(PROBE, ".probe-plugin"), (PROBE_TWO, ".probe-two-plugin")] {
        let copy = &probe_places(&computer.home(), host).candidates[0];
        Computer::plugin_copy(copy, manifest, Pieces::Whole);
    }
    let (spawner, _) = recording_spawner();
    let chat = chat_with(spawner, &computer);
    let told = |host: &str| {
        let seat = Seat::parse(host).expect("a seat");
        let session = chat
            .start(&seat, Purpose::Assistant, None)
            .expect("a session");
        chat.say(&session.id, "Run Setup in it.").expect("sent");
        let launches = PROBE_LAUNCHES.lock().unwrap();
        let launch = launches.iter().find(|l| l.mcp_url.contains(&session.id));
        launch.expect("it was launched").instructions.clone()
    };
    let skills = installs::current(PROBE).expect("the copy").join("skills");
    let words = told(PROBE);
    assert!(words.contains(&skills.display().to_string()), "{words}");
    let words = told(PROBE_TWO);
    assert!(!words.contains("SKILL.md"), "{words}");
}

#[test]
fn messages_written_during_a_turn_go_one_a_turn_in_order_and_an_edit_goes_edited() {
    use nightshift_application::app::chat::line::LineChange;
    let computer = Computer::new("line-order");
    computer.install_all();
    let (spawner, _) = recording_spawner();
    let chat = chat_with(spawner, &computer);
    let id = probe_session(&chat);
    assert!(
        !chat.say(&id, "one").expect("it is sent"),
        "a free agent takes it at once"
    );
    for text in ["two", "three", "four"] {
        assert!(
            chat.say(&id, text).expect("it waits"),
            "{text} waits in the line"
        );
    }
    let line = chat.line(&id).expect("the line reads");
    let third = line.messages[1].id.clone();
    chat.change_line(
        &id,
        LineChange::Edit {
            id: third.clone(),
            text: "three, edited".into(),
            attachments: None,
        },
        Some(line.revision),
    )
    .expect("the edit is kept");
    // A change made from the view before that edit is refused, and changes nothing.
    let refused = chat.change_line(&id, LineChange::Remove { id: third }, Some(line.revision));
    assert!(matches!(refused, Err(ChatError::Stale(_))), "{refused:?}");
    assert_eq!(waiting(&chat, &id).len(), 3);

    let agent = Arc::clone(&hooks_of(&id)[0]);
    for (round, left) in [(1, 2), (2, 1), (3, 0)] {
        turn_ends(&agent);
        assert_eq!(waiting(&chat, &id).len(), left, "after turn {round}");
    }
    turn_ends(&agent);
    assert_eq!(
        received(&id),
        [
            ("send", "one"),
            ("send", "two"),
            ("send", "three, edited"),
            ("send", "four")
        ]
        .map(|(how, text)| (how, text.to_owned()))
    );
    // Each went as a turn of its own.
    let turns: Vec<i64> = kept(&chat, &id)
        .into_iter()
        .filter(|(_, kind)| kind == "message")
        .map(|(turn, _)| turn)
        .collect();
    assert_eq!(turns, [1, 2, 3, 4]);
}

#[test]
fn together_sends_all_that_wait_as_one_turn_and_a_host_change_keeps_the_line() {
    use nightshift_application::app::chat::line::LineChange;
    use nightshift_application::app::chat::{Change, Part};
    let computer = Computer::new("line-together");
    computer.install_all();
    let (spawner, _) = recording_spawner();
    let chat = chat_with(spawner, &computer);
    let id = probe_session(&chat);
    chat.say(&id, "one").expect("it is sent");
    for text in ["two", "three", "four"] {
        chat.say(&id, text).expect("it waits");
    }
    let revision = chat.line(&id).expect("the line reads").revision;
    chat.change_line(&id, LineChange::Mode("together".into()), Some(revision))
        .expect("the mode is kept");
    // The conversation moves to another model with messages waiting: the line stays as it is.
    chat.change(
        &id,
        Change {
            host: None,
            connection: Part::Keep,
            model: Part::Set("beta".into()),
            effort: Part::Keep,
        },
    )
    .expect("the conversation moves");
    assert_eq!(
        waiting(&chat, &id),
        ["two", "three", "four"].map(|text| (text.to_owned(), "waiting".to_owned()))
    );
    assert_eq!(received(&id).len(), 1, "a move sends nothing");
    // The person sends the first one; the agent that now runs gets all three as one turn.
    let line = chat.line(&id).expect("the line reads");
    chat.change_line(
        &id,
        LineChange::SendNow {
            id: line.messages[0].id.clone(),
        },
        Some(line.revision),
    )
    .expect("it is sent");
    turn_ends(hooks_of(&id).last().expect("the agent started again"));
    assert_eq!(
        received(&id),
        [("send", "one"), ("send", "two"), ("send", "three\n\nfour")]
            .map(|(how, text)| (how, text.to_owned()))
    );
    assert_eq!(waiting(&chat, &id), []);
}

#[test]
fn send_now_goes_into_a_running_turn_where_the_agent_takes_it_and_next_where_it_cannot() {
    use nightshift_application::app::chat::line::{LineChange, Went};
    let computer = Computer::new("line-now");
    computer.install_all();
    let (spawner, _) = recording_spawner();
    let chat = chat_with(spawner, &computer);
    let id = probe_session(&chat);
    chat.say(&id, "one").expect("it is sent");
    chat.say(&id, "two").expect("it waits");
    chat.say(&id, "stop, do this instead").expect("it waits");
    let line = chat.line(&id).expect("the line reads");
    let urgent = line.messages[1].id.clone();

    // This agent cannot be redirected: the message goes to the front, and the answer says so.
    let (after, went) = chat
        .change_line(
            &id,
            LineChange::SendNow { id: urgent.clone() },
            Some(line.revision),
        )
        .expect("it is moved");
    assert_eq!(went, Some(Went::Next));
    assert_eq!(after.messages[0].text, "stop, do this instead");
    assert_eq!(received(&id).len(), 1);

    // One that can: the message goes into the running turn, and leaves the line.
    PROBE_REDIRECTS.store(true, std::sync::atomic::Ordering::SeqCst);
    let (after, went) = chat
        .change_line(
            &id,
            LineChange::SendNow { id: urgent },
            Some(after.revision),
        )
        .expect("it is sent");
    PROBE_REDIRECTS.store(false, std::sync::atomic::Ordering::SeqCst);
    assert_eq!(went, Some(Went::Now));
    assert_eq!(
        received(&id).last(),
        Some(&("redirect", "stop, do this instead".to_owned()))
    );
    assert_eq!(
        after
            .messages
            .iter()
            .map(|m| m.text.as_str())
            .collect::<Vec<_>>(),
        ["two"]
    );
    // The conversation holds it as the person's message, once.
    let said: Vec<String> = chat.detail(&id).expect("the session reads")["events"]
        .as_array()
        .expect("its events")
        .iter()
        .filter(|e| e["event"]["kind"] == "message")
        .map(|e| e["event"]["text"].as_str().unwrap_or("").to_owned())
        .collect();
    assert_eq!(said, ["one", "stop, do this instead"]);
}

/// An app that is gone, as the store names one.
const GONE_APP: &str = "999999 Thu Jan  1 00:00:00 1970";

/// Name `app` as the one that holds every turn this process holds, as if it had run them.
fn run_by(app_folder: &std::path::Path, app: &str) {
    use nightshift_application::crew::agent_process::this_app;
    use nightshift_application::system::app_store::AppStore;
    let store = AppStore::open(app_folder).expect("the store opens");
    for (id, holder) in store.held_turns().expect("the turns read") {
        if holder == this_app() {
            assert!(store.end_turn(&id, &holder, None).expect("it is let go"));
            assert!(store.take_turn(&id, app).expect("it is taken"));
        }
    }
}

/// A process that runs until it is ended, and its name as a record gives it.
fn another_process() -> (std::process::Child, String) {
    let other = std::process::Command::new("sleep")
        .arg("60")
        .spawn()
        .expect("another process");
    let pid = other.id().to_string();
    let named = format!(
        "{pid} {}",
        nightshift_application::system::process::start_time(&pid)
    );
    (other, named)
}

/// An agent the app that is gone started, still at work.
fn agent_left_at_work(app_folder: &std::path::Path) -> std::process::Child {
    let (agent, named) = another_process();
    let roll = app_folder.join("agents");
    std::fs::create_dir_all(&roll).expect("the roll");
    let record = roll.join(agent.id().to_string());
    std::fs::write(record, format!("{named}\n{GONE_APP}\n")).expect("the agent is on it");
    agent
}

/// An app on this computer's store, with the conversations it finds there.
fn opened(computer: &Computer) -> Arc<Chat> {
    let (spawner, _) = recording_spawner();
    let chat = chat_with(spawner, computer);
    chat.load().expect("the sessions load");
    chat
}

/// The app's store as a stop in the middle of handing messages over leaves it: of a session's
/// first three waiting messages, one the conversation never took, one it took with nothing
/// after, and one the agent answered.
fn stopped_while_handing_over(computer: &Computer, id: &str) {
    use nightshift_application::system::app_store::{AppStore, KeptEvent, Line, Queued};
    let store = AppStore::open(&computer.root.join("app")).expect("the store opens");
    let line = store.line(id).expect("the line reads");
    let going = |m: &Queued, turn: i64| Queued {
        state: "sending".into(),
        turn,
        ..m.clone()
    };
    store
        .put_line(
            id,
            &Line {
                revision: line.revision + 1,
                mode: line.mode.clone(),
                messages: vec![
                    going(&line.messages[0], 9),
                    going(&line.messages[1], 2),
                    going(&line.messages[2], 3),
                    line.messages[3].clone(),
                ],
            },
        )
        .expect("the line is kept");
    let said = |seq: i64, turn: i64, role: &str, text: &str| KeptEvent {
        seq,
        turn,
        at: "2026-12-13T02:00:00Z".into(),
        json: json!({ "kind": "message", "role": role, "text": text }).to_string(),
    };
    for event in [
        said(10, 2, "user", "left, then silence"),
        said(11, 3, "user", "left and was answered"),
        said(12, 3, "assistant", "Done."),
    ] {
        store.append_event(id, &event).expect("the event is kept");
    }
    drop(store);
}

#[test]
fn a_restart_keeps_the_line_and_never_resends_a_message_it_cannot_vouch_for() {
    use nightshift_application::app::chat::line::LineChange;
    let computer = Computer::new("line-restart");
    computer.install_all();
    let (spawner, _) = recording_spawner();
    let chat = chat_with(spawner, &computer);
    let id = probe_session(&chat);
    chat.say(&id, "one").expect("it is sent");
    for text in [
        "never left",
        "left, then silence",
        "left and was answered",
        "still waiting",
    ] {
        chat.say(&id, text).expect("it waits");
    }
    // The app stops in the middle of handing messages over. Three were marked as going out:
    // one the conversation never took, one it took with nothing after, one the agent answered.
    drop(chat);
    stopped_while_handing_over(&computer, &id);
    run_by(&computer.root.join("app"), GONE_APP);

    let (again_spawner, _) = recording_spawner();
    let again = chat_with(again_spawner, &computer);
    again.load().expect("the sessions load");
    assert_eq!(
        waiting(&again, &id),
        [
            ("never left", "waiting"),
            ("left, then silence", "uncertain"),
            ("still waiting", "waiting")
        ]
        .map(|(text, state)| (text.to_owned(), state.to_owned()))
    );
    // Nothing was sent by the restart itself.
    assert_eq!(received(&id), [("send", "one".to_owned())]);

    // Turns go by: the waiting ones go, the uncertain one stays until the person settles it.
    again.send(&id, "back again").expect("it is sent");
    let agent = Arc::clone(hooks_of(&id).last().expect("the agent started again"));
    turn_ends(&agent);
    turn_ends(&agent);
    turn_ends(&agent);
    assert_eq!(
        received(&id)[1..],
        [
            ("send", "back again"),
            ("send", "never left"),
            ("send", "still waiting")
        ]
        .map(|(how, text)| (how, text.to_owned()))
    );
    assert_eq!(
        waiting(&again, &id),
        [("left, then silence".to_owned(), "uncertain".to_owned())]
    );
    // The person says it never arrived: it goes once more, in its turn.
    let line = again.line(&id).expect("the line reads");
    again
        .change_line(
            &id,
            LineChange::Settle {
                id: line.messages[0].id.clone(),
                again: true,
            },
            Some(line.revision),
        )
        .expect("it is settled");
    assert_eq!(
        waiting(&again, &id),
        [("left, then silence".to_owned(), "waiting".to_owned())],
        "it waits for the turn that is running"
    );
    turn_ends(&agent);
    assert_eq!(
        received(&id).last(),
        Some(&("send", "left, then silence".to_owned()))
    );
    assert_eq!(waiting(&again, &id), []);
}

/// A command an agent of the conversation began and has not finished.
fn begins_a_command(id: &str) {
    use nightshift_domain::chat::Event;
    let agent = Arc::clone(hooks_of(id).last().expect("its agent"));
    (agent.host_session)("host-1".into());
    (agent.event)(Event::ToolCall {
        id: "call-1".into(),
        name: "Bash".into(),
        input: json!({ "command": "sleep 60" }),
    });
}

/// A conversation's events as [`kept`] gives them.
fn events<const N: usize>(all: [(i64, &str); N]) -> Vec<(i64, String)> {
    all.map(|(turn, kind)| (turn, kind.to_owned())).to_vec()
}

/// Waits until the conversation holds just these events, which another app or its end brings.
fn comes_to_hold(chat: &Chat, id: &str, expected: &[(i64, String)]) {
    for _ in 0..100 {
        if kept(chat, id) == expected {
            return;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    assert_eq!(kept(chat, id), expected);
}

#[test]
fn a_reply_the_app_ended_in_the_middle_of_is_closed_once_when_it_opens_again() {
    let computer = Computer::new("left-open");
    computer.install_all();
    let chat = opened(&computer);
    let id = probe_session(&chat);
    chat.say(&id, "Build it.").expect("it is sent");
    begins_a_command(&id);
    let whole = probe_session(&chat);
    chat.say(&whole, "one").expect("it is sent");
    turn_ends(&hooks_of(&whole)[0]);
    drop(chat);
    run_by(&computer.root.join("app"), GONE_APP);

    for _ in 0..2 {
        let again = opened(&computer);
        let closed = events([(1, "message"), (1, "tool-call"), (1, "interrupted")]);
        assert_eq!(kept(&again, &id), closed);
        assert_eq!(
            kept(&again, &whole),
            events([(1, "message"), (1, "turn-end")])
        );
    }
    // The next agent is told what it was asked when it was stopped.
    let again = opened(&computer);
    again.say(&id, "Go on.").expect("it is sent");
    let handed = received(&id).last().expect("a message").1.clone();
    assert!(handed.contains("Build it."), "{handed}");
    assert!(handed.ends_with("Go on."), "{handed}");
}

/// One event of the person's or the agent's as the store keeps it.
fn stored_event(
    seq: i64,
    turn: i64,
    event: &Value,
) -> nightshift_application::system::app_store::KeptEvent {
    nightshift_application::system::app_store::KeptEvent {
        seq,
        turn,
        at: "2026-12-13T02:00:00Z".into(),
        json: event.to_string(),
    }
}

#[test]
fn a_turn_another_app_is_in_the_middle_of_is_followed_and_not_closed() {
    use nightshift_application::app::chat::line::{LineChange, Went};
    use nightshift_application::system::app_store::{AppStore, Line};
    let computer = Computer::new("left-elsewhere");
    computer.install_all();
    let first = opened(&computer);
    let id = probe_session(&first);
    first.say(&id, "one").expect("it is sent");
    begins_a_command(&id);
    let (mut other, named) = another_process();
    run_by(&computer.root.join("app"), &named);

    let beside = opened(&computer);
    assert_eq!(kept(&beside, &id), kept(&first, &id));
    // A message written in this app waits for the turn, and the app that runs it sends it.
    assert!(beside.say(&id, "two").expect("it waits"));
    assert!(matches!(
        beside.send(&id, "at once"),
        Err(ChatError::Answering)
    ));
    let line = beside.line(&id).expect("the line reads");
    let (line, went) = beside
        .change_line(
            &id,
            LineChange::SendNow {
                id: line.messages[0].id.clone(),
            },
            Some(line.revision),
        )
        .expect("it stays in the line");
    assert_eq!(went, Some(Went::Next));
    let store = AppStore::open(&computer.root.join("app")).expect("the store opens");
    let (seq, _) = store.last_event(&id).expect("its last event");
    let end = json!({ "kind": "turn-end", "isError": false });
    assert!(store
        .end_turn(&id, &named, Some(&stored_event(seq + 1, 1, &end)))
        .expect("the turn ends"));
    assert!(store.take_turn(&id, &named).expect("the next begins"));
    let emptied = Line {
        messages: Vec::new(),
        ..line
    };
    store.put_line(&id, &emptied).expect("the line is kept");
    let two = json!({ "kind": "message", "role": "user", "text": "two" });
    store
        .append_event(&id, &stored_event(seq + 2, 2, &two))
        .expect("it is kept");
    let mut whole = events([
        (1, "message"),
        (1, "tool-call"),
        (1, "turn-end"),
        (2, "message"),
    ]);
    comes_to_hold(&beside, &id, &whole);
    assert!(store
        .end_turn(&id, &named, Some(&stored_event(seq + 3, 2, &end)))
        .expect("the turn ends"));
    whole.extend(events([(2, "turn-end")]));
    comes_to_hold(&beside, &id, &whole);
    assert_eq!(received(&id).len(), 1, "the app beside it sent nothing");
    // Its turn is over, so the app beside it may answer now.
    assert!(!beside.say(&id, "three").expect("it is sent"));
    other.kill().expect("it ends");
    other.wait().expect("it is gone");
}

#[test]
fn a_turn_another_app_began_and_ended_between_two_looks_is_shown() {
    let computer = Computer::new("left-between");
    computer.install_all();
    let chat = opened(&computer);
    let id = probe_session(&chat);
    let beside = opened(&computer);
    chat.say(&id, "one").expect("it is sent");
    turn_ends(&hooks_of(&id)[0]);
    let whole = events([(1, "message"), (1, "turn-end")]);
    assert_eq!(kept(&chat, &id), whole);
    comes_to_hold(&beside, &id, &whole);
}

#[test]
fn a_turn_whose_app_ends_later_is_closed_then_whatever_was_changed_beside_it() {
    use nightshift_domain::delegation::AskBefore;
    let computer = Computer::new("left-later");
    computer.install_all();
    let chat = opened(&computer);
    let id = probe_session(&chat);
    let beside = opened(&computer);
    chat.say(&id, "one").expect("it is sent");
    begins_a_command(&id);
    drop(chat);
    let (mut other, named) = another_process();
    run_by(&computer.root.join("app"), &named);
    // What the person changes in the app beside it says nothing of the turn.
    beside.rename(&id, "Harbor").expect("it is renamed");
    beside
        .ask_before(&id, AskBefore::Never)
        .expect("it is kept");
    beside.choose_character(&id, None).expect("it is kept");

    let mut thread = events([(1, "message"), (1, "tool-call")]);
    let again = opened(&computer);
    assert_eq!(kept(&again, &id), thread);
    other.kill().expect("it ends");
    other.wait().expect("it is gone");
    thread.extend(events([(1, "interrupted")]));
    for app in [&beside, &again] {
        comes_to_hold(app, &id, &thread);
    }
}

#[test]
fn a_turn_is_closed_when_its_app_ended_while_its_agent_was_being_started() {
    let computer = Computer::new("left-starting");
    computer.install_all();
    let app = computer.root.join("app");
    let claude = Seat {
        host: "claude".into(),
        connection: None,
        model: None,
        effort: None,
    };
    let ends_while_starting = |ends: bool| {
        let folder = app.clone();
        let spawner: Spawner = Arc::new(move |_, _, _, _| {
            if ends {
                run_by(&folder, GONE_APP);
            }
            Err("it did not start".to_owned())
        });
        let chat = chat_with(spawner, &computer);
        let id = chat
            .start(&claude, Purpose::Assistant, None)
            .expect("a session")
            .id;
        assert!(chat.say(&id, "one").is_err());
        drop(chat);
        run_by(&app, GONE_APP);
        kept(&opened(&computer), &id)
    };
    let mut thread = events([(1, "message"), (1, "error")]);
    assert_eq!(ends_while_starting(false), thread, "it said why itself");
    thread.extend(events([(1, "interrupted")]));
    assert_eq!(ends_while_starting(true), thread);
}

#[test]
fn a_turn_another_app_began_after_a_gone_one_is_not_closed_in_its_middle() {
    use nightshift_application::system::app_store::AppStore;
    let computer = Computer::new("left-taken-over");
    computer.install_all();
    let app = computer.root.join("app");
    let chat = opened(&computer);
    let id = probe_session(&chat);
    chat.say(&id, "one").expect("it is sent");
    begins_a_command(&id);
    drop(chat);
    run_by(&app, GONE_APP);
    let mut agent = agent_left_at_work(&app);
    let beside = opened(&computer);

    // Another app closed the turn and began the next one before this one saw the agent leave.
    let (mut other, named) = another_process();
    let store = AppStore::open(&app).expect("the store opens");
    let (seq, _) = store.last_event(&id).expect("its last event");
    let broke_off = json!({ "kind": "interrupted", "text": "" });
    assert!(store
        .end_turn(&id, GONE_APP, Some(&stored_event(seq + 1, 1, &broke_off)))
        .expect("it is closed"));
    assert!(store.take_turn(&id, &named).expect("the next begins"));
    let two = json!({ "kind": "message", "role": "user", "text": "two" });
    store
        .append_event(&id, &stored_event(seq + 2, 2, &two))
        .expect("it is kept");
    agent.kill().expect("it ends");
    agent.wait().expect("it is gone");
    let mut thread = events([
        (1, "message"),
        (1, "tool-call"),
        (1, "interrupted"),
        (2, "message"),
    ]);
    comes_to_hold(&beside, &id, &thread);
    assert!(beside.say(&id, "three").expect("it waits"));
    let answer = json!({ "kind": "message", "role": "assistant", "text": "Done." });
    store
        .append_event(&id, &stored_event(seq + 3, 2, &answer))
        .expect("it is kept");
    thread.extend(events([(2, "message")]));
    comes_to_hold(&beside, &id, &thread);
    assert_eq!(received(&id).len(), 1, "no second agent was given anything");
    other.kill().expect("it ends");
    other.wait().expect("it is gone");
}

#[test]
fn a_message_sent_while_the_agent_of_a_gone_app_still_works_goes_once_it_has_left() {
    let computer = Computer::new("left-at-work");
    computer.install_all();
    let app = computer.root.join("app");
    let chat = opened(&computer);
    let id = probe_session(&chat);
    chat.say(&id, "one").expect("it is sent");
    begins_a_command(&id);
    drop(chat);
    run_by(&app, GONE_APP);
    let mut agent = agent_left_at_work(&app);

    let again = opened(&computer);
    for text in ["two", "three"] {
        assert!(again.say(&id, text).expect("it waits"));
    }
    assert_eq!(hooks_of(&id).len(), 1, "no agent starts beside it");
    let mut thread = events([(1, "message"), (1, "tool-call")]);
    assert_eq!(kept(&again, &id), thread);
    agent.kill().expect("it ends");
    agent.wait().expect("it is gone");
    thread.extend(events([(1, "interrupted"), (2, "message")]));
    comes_to_hold(&again, &id, &thread);
    // The message is kept first and handed to the next agent after that.
    for _ in 0..100 {
        if received(&id).len() > 1 {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let last = received(&id).last().expect("a message").1.clone();
    assert!(last.ends_with("two"), "{last}");
    assert_eq!(
        waiting(&again, &id),
        [("three".to_owned(), "waiting".to_owned())]
    );
}

/// A project with one shift going, on the person's list; answers its id.
fn project_with_a_run(computer: &Computer) -> String {
    let project = computer.root.join("harbor");
    let state = project.join(".nightshift");
    std::fs::create_dir_all(state.join("shifts/night/runtime")).unwrap();
    std::fs::write(state.join("state-version"), "5\n").unwrap();
    lists::write_record(
        state.join("shifts/night/punch-list.md"),
        "# Punch List — night\n\n## Items\n\n- [ ] **1. Keep the heading.** <!-- id: aa11 -->\n",
    )
    .unwrap();
    std::fs::write(state.join("shifts/night/runtime/.shift-armed"), "").unwrap();
    nightshift_application::app::projects::add(&project.display().to_string(), true)
        .expect("the project is listed")
        .1
        .id
}

#[test]
fn a_conversation_begun_in_a_linked_folder_is_one_of_the_project_the_link_names() {
    use nightshift_application::app::projects;
    let computer = Computer::new("linked-project");
    computer.install_all();
    let code = computer.root.join("harbor/code");
    std::fs::create_dir_all(&code).unwrap();
    let (_, listed) =
        projects::add(&code.display().to_string(), true).expect("the repository is listed");
    let (spawner, _) = recording_spawner();
    let chat = chat_with(spawner, &computer);
    let seat = Seat::parse("probe-host").expect("a seat");
    let session = chat
        .start(&seat, Purpose::Plan, Some(listed.id))
        .expect("a session");

    // The folder around the repository becomes a project, and the repository's link names it.
    let harbor = project_with_a_run(&computer);
    std::fs::write(
        code.join(".nightshift-link"),
        format!("{}\n", computer.root.join("harbor").display()),
    )
    .unwrap();
    let project_in = |chat: &Chat| {
        chat.session(&session.id)
            .expect("the session is kept")
            .project_id
    };
    chat.follow_projects().expect("the sessions follow");
    assert_eq!(project_in(&chat), Some(harbor.clone()));
    let (again_spawner, _) = recording_spawner();
    let again = chat_with(again_spawner, &computer);
    again.load().expect("the sessions load");
    assert_eq!(project_in(&again), Some(harbor));
}

#[test]
fn a_run_session_that_changes_agent_starts_from_the_runs_records_alone() {
    use nightshift_application::app::chat::{Change, Part};
    use nightshift_domain::chat::Event;
    let computer = Computer::new("run-handoff");
    computer.install_all();
    let project_id = project_with_a_run(&computer);
    agents::save_key(PROBE, "api-key", "made-up-key-0001").expect("the key is saved");
    let (spawner, _) = recording_spawner();
    let chat = chat_with(spawner, &computer);
    let seat = Seat::parse("probe-host").expect("a seat");
    let moved = Change {
        host: None,
        connection: Part::Keep,
        model: Part::Keep,
        effort: Part::Keep,
    };

    // A session about the shift: its secret-sounding words must reach no other agent.
    let shift = chat
        .start_on(&seat, Purpose::Shift, Some(project_id), None)
        .expect("a run session");
    assert_eq!(
        shift.shift_id.as_deref(),
        Some("night"),
        "the only run going is the one meant"
    );
    chat.send(&shift.id, "the staging password is hunter2")
        .expect("it is sent");
    let first = Arc::clone(&hooks_of(&shift.id)[0]);
    (first.event)(Event::Message {
        assistant: true,
        text: "Noted, and here is a long answer.".into(),
    });
    turn_ends(&first);
    chat.change(
        &shift.id,
        Change {
            connection: Part::Set("api-key".into()),
            ..moved.clone()
        },
    )
    .expect("it moves to another connection");
    chat.send(&shift.id, "carry on").expect("it is sent");
    let launches = PROBE_LAUNCHES.lock().unwrap().clone();
    let of_run: Vec<_> = launches
        .iter()
        .filter(|l| l.mcp_url.contains(&shift.id))
        .collect();
    let taken_over = of_run.last().expect("a second start");
    assert_eq!(of_run.len(), 2);
    assert_eq!(
        taken_over.resume, None,
        "no session id crosses to another connection"
    );
    assert!(
        taken_over
            .instructions
            .contains("Handoff from the shift's records:"),
        "{}",
        taken_over.instructions
    );
    assert!(
        taken_over
            .instructions
            .contains("- Item in hand: 1. Keep the heading."),
        "{}",
        taken_over.instructions
    );
    for said in [
        "hunter2",
        "Noted, and here is a long answer",
        "the staging password",
    ] {
        assert!(
            !taken_over.instructions.contains(said),
            "{said} crossed over"
        );
    }
    // The person still sees all of it.
    let kept = chat.detail(&shift.id).expect("the session reads");
    assert!(kept["events"].to_string().contains("hunter2"));
}

#[test]
fn an_ordinary_conversation_is_still_handed_on_when_it_changes_agent() {
    use nightshift_application::app::chat::{Change, Part};
    use nightshift_domain::chat::Event;
    let computer = Computer::new("plain-handoff");
    computer.install_all();
    agents::save_key(PROBE, "api-key", "made-up-key-0001").expect("the key is saved");
    let (spawner, _) = recording_spawner();
    let chat = chat_with(spawner, &computer);
    let seat = Seat::parse("probe-host").expect("a seat");
    let moved = Change {
        host: None,
        connection: Part::Keep,
        model: Part::Keep,
        effort: Part::Keep,
    };
    let plain = chat
        .start(&seat, Purpose::Assistant, None)
        .expect("a session");
    chat.send(&plain.id, "remember the colour teal")
        .expect("it is sent");
    let agent = Arc::clone(&hooks_of(&plain.id)[0]);
    (agent.event)(Event::Message {
        assistant: true,
        text: "Teal it is.".into(),
    });
    turn_ends(&agent);
    chat.change(
        &plain.id,
        Change {
            connection: Part::Set("api-key".into()),
            ..moved
        },
    )
    .expect("it moves");
    chat.send(&plain.id, "which colour?").expect("it is sent");
    let launches = PROBE_LAUNCHES.lock().unwrap().clone();
    let handed = launches
        .iter()
        .rfind(|l| l.mcp_url.contains(&plain.id))
        .expect("a second start");
    assert!(
        handed.instructions.contains("remember the colour teal"),
        "{}",
        handed.instructions
    );
}

/// Say `text` in a session and have its agent answer and end the turn. `host_turn` is the name
/// the host gives the turn, for a host that names its turns.
fn exchange(chat: &Chat, id: &str, text: &str, answer: &str, host_turn: Option<&str>) {
    use nightshift_domain::chat::Event;
    chat.send(id, text).expect("it is sent");
    let agent = Arc::clone(hooks_of(id).last().expect("its agent"));
    if let Some(turn) = host_turn {
        (agent.event)(Event::HostTurn(turn.to_owned()));
    }
    (agent.event)(Event::Message {
        assistant: true,
        text: answer.to_owned(),
    });
    turn_ends(&agent);
}

/// The person's and the agent's messages a session keeps, in order, each with its number.
fn said(chat: &Chat, id: &str) -> Vec<(i64, String, String)> {
    chat.detail(id).expect("the session reads")["events"]
        .as_array()
        .expect("its events")
        .iter()
        .filter(|e| e["event"]["kind"] == "message")
        .map(|e| {
            (
                e["seq"].as_i64().expect("a number"),
                e["event"]["role"].as_str().expect("a role").to_owned(),
                e["event"]["text"].as_str().expect("a text").to_owned(),
            )
        })
        .collect()
}

fn launches_of(id: &str) -> Vec<Launch> {
    PROBE_LAUNCHES
        .lock()
        .unwrap()
        .iter()
        .filter(|l| l.mcp_url.contains(id))
        .cloned()
        .collect()
}

#[test]
fn editing_the_second_of_four_messages_starts_from_it_and_the_old_conversation_remains() {
    let computer = Computer::new("rewind-history");
    computer.install_all();
    let (spawner, _) = recording_spawner();
    let chat = chat_with(spawner, &computer);
    let id = probe_session(&chat);
    for (text, answer) in [
        ("first question", "first answer"),
        ("second question", "second answer"),
        ("third question", "third answer"),
        ("fourth question", "fourth answer"),
    ] {
        exchange(&chat, &id, text, answer, None);
    }
    let before = said(&chat, &id);
    let second = before
        .iter()
        .find(|(_, _, text)| text == "second question")
        .expect("the second message")
        .0;
    let handed_before = received(&id).len();

    let (new, how) = chat
        .rewind(&id, second, "second question, asked better")
        .expect("it rewinds");
    assert_eq!(how, "history", "this agent names no turns to fork through");
    assert_ne!(new.id, id);

    // The old conversation is as it was, in the list, and its agent was handed nothing.
    assert_eq!(said(&chat, &id), before);
    assert_eq!(received(&id).len(), handed_before);
    assert_eq!(
        launches_of(&id).len(),
        1,
        "no second agent on the old conversation"
    );
    let listed: Vec<String> = chat.list().into_iter().map(|s| s.id).collect();
    assert!(listed.contains(&id) && listed.contains(&new.id));

    // The new one starts from the message: what came before it, then the new words.
    let texts: Vec<String> = said(&chat, &new.id)
        .into_iter()
        .map(|(_, _, t)| t)
        .collect();
    assert_eq!(
        texts,
        [
            "first question",
            "first answer",
            "second question, asked better"
        ]
    );
    let detail = chat.detail(&new.id).expect("the session reads");
    let note = detail["events"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["event"]["kind"] == "rewind")
        .expect("the thread says where it came from");
    assert_eq!(note["event"]["from"], id.as_str());
    assert_eq!(note["event"]["how"], "history");
    assert_eq!(
        received(&new.id),
        [("send", "second question, asked better".to_owned())]
    );
    let started = launches_of(&new.id);
    assert_eq!(started.len(), 1);
    assert_eq!(
        (started[0].resume.as_deref(), started[0].fork.as_deref()),
        (None, None)
    );
    assert!(started[0].instructions.contains("first answer"));
    for later in ["second question", "second answer", "third", "fourth"] {
        assert!(
            !started[0].instructions.contains(later),
            "{later} was said after the point and must not be carried"
        );
    }

    // Only one of the person's own messages can be rewound to, with something to say.
    let an_answer = before
        .iter()
        .find(|(_, role, _)| role == "assistant")
        .unwrap()
        .0;
    for (seq, text) in [(an_answer, "again"), (9_999, "again"), (second, "  ")] {
        assert!(matches!(
            chat.rewind(&id, seq, text),
            Err(ChatError::Invalid(_))
        ));
    }
    assert_eq!(chat.list().len(), 2, "a refused rewind starts nothing");
}

#[test]
fn a_host_that_forks_is_asked_to_fork_through_the_turn_before_the_message() {
    use nightshift_application::app::chat::{Change, Part};
    let computer = Computer::new("rewind-fork");
    computer.install_all();
    agents::save_key(PROBE, "api-key", "made-up-key-0001").expect("the key is saved");
    let (spawner, _) = recording_spawner();
    let chat = chat_with(spawner, &computer);
    let id = probe_session(&chat);
    chat.send(&id, "first question").expect("it is sent");
    let agent = Arc::clone(&hooks_of(&id)[0]);
    (agent.host_session)("thread-1".to_owned());
    (agent.event)(nightshift_domain::chat::Event::HostTurn("turn-1".into()));
    (agent.event)(nightshift_domain::chat::Event::Message {
        assistant: true,
        text: "first answer".into(),
    });
    turn_ends(&agent);
    exchange(
        &chat,
        &id,
        "second question",
        "second answer",
        Some("turn-2"),
    );
    exchange(&chat, &id, "third question", "third answer", Some("turn-3"));
    let third = said(&chat, &id)
        .into_iter()
        .find(|(_, _, text)| text == "third question")
        .expect("the third message")
        .0;

    let (new, how) = chat
        .rewind(&id, third, "another third")
        .expect("it rewinds");
    assert_eq!(how, "fork");
    let started = launches_of(&new.id);
    assert_eq!(
        (started[0].resume.as_deref(), started[0].fork.as_deref()),
        (Some("thread-1"), Some("turn-2")),
        "the old thread is forked through the turn before the message"
    );
    assert!(
        !started[0].instructions.contains("first answer"),
        "a fork carries the conversation itself, so nothing is retold"
    );
    // The fork has a thread of its own; a later start resumes that one and forks nothing.
    // An agent that stops before the host made the fork leaves it to the next one: the thread
    // that was rewound is never carried on.
    // Nor by the app that opens next, which finds only what was kept.
    chat.stop_session(&new.id).expect("it stops");
    let chat = opened(&computer);
    chat.send(&new.id, "are you there?").expect("it is sent");
    let retried = launches_of(&new.id);
    assert_eq!(
        (retried[1].resume.as_deref(), retried[1].fork.as_deref()),
        (Some("thread-1"), Some("turn-2"))
    );
    let forked = Arc::clone(&hooks_of(&new.id)[1]);
    (forked.host_session)("thread-2".to_owned());
    turn_ends(&forked);
    chat.stop_session(&new.id).expect("it stops");
    chat.send(&new.id, "and then?").expect("it is sent");
    let again = launches_of(&new.id);
    let last = again.last().expect("a second start");
    assert_eq!(
        (last.resume.as_deref(), last.fork.as_deref()),
        (Some("thread-2"), None)
    );

    // A conversation that moved to another connection is not the host's one thread any more.
    chat.change(
        &id,
        Change {
            host: None,
            connection: Part::Set("api-key".into()),
            model: Part::Keep,
            effort: Part::Keep,
        },
    )
    .expect("it moves");
    exchange(
        &chat,
        &id,
        "fourth question",
        "fourth answer",
        Some("turn-9"),
    );
    let fourth = said(&chat, &id)
        .into_iter()
        .find(|(_, _, text)| text == "fourth question")
        .expect("the fourth message")
        .0;
    let (_, how) = chat
        .rewind(&id, fourth, "another fourth")
        .expect("it rewinds");
    assert_eq!(how, "history");
    // Nor for a message from before the move: its turns are in the thread that was left.
    let (_, how) = chat
        .rewind(&id, third, "a third again")
        .expect("it rewinds");
    assert_eq!(how, "history");
}

#[test]
fn a_conversation_with_a_runs_agent_is_not_rewound() {
    let computer = Computer::new("rewind-run");
    computer.install_all();
    let project_id = project_with_a_run(&computer);
    let (spawner, _) = recording_spawner();
    let chat = chat_with(spawner, &computer);
    let seat = Seat::parse("probe-host").expect("a seat");
    let shift = chat
        .start_on(&seat, Purpose::Shift, Some(project_id), None)
        .expect("a run session");
    exchange(&chat, &shift.id, "tick item one", "Done.", None);
    let first = said(&chat, &shift.id)[0].0;
    let refused = chat.rewind(&shift.id, first, "tick item two instead");
    assert!(
        matches!(&refused, Err(ChatError::Invalid(why)) if why.contains("shift")),
        "{refused:?}"
    );
    assert_eq!(
        chat.list().len(),
        1,
        "no second conversation, so no second agent"
    );
    assert_eq!(launches_of(&shift.id).len(), 1);
}

/// A spawner that keeps each line the agent is written, beside what it was started with.
fn hearing_spawner() -> (Spawner, Started, Arc<Mutex<Vec<String>>>) {
    use std::io::BufRead as _;
    let started: Started = Arc::new(Mutex::new(Vec::new()));
    let heard_lines = Arc::new(Mutex::new(Vec::new()));
    let (seen, kept) = (Arc::clone(&started), Arc::clone(&heard_lines));
    let spawner: Spawner = Arc::new(move |command, args, _cwd, env| {
        seen.lock()
            .unwrap()
            .push((command.to_owned(), args.to_vec(), env.to_vec()));
        let (agent_out, printed) = std::io::pipe().map_err(|e| e.to_string())?;
        let (heard, agent_in) = std::io::pipe().map_err(|e| e.to_string())?;
        let kept = Arc::clone(&kept);
        std::thread::spawn(move || {
            for line in std::io::BufReader::new(heard).lines().map_while(Result::ok) {
                kept.lock().unwrap().push(line);
            }
            drop(printed);
        });
        Ok(Pipes {
            stdin: Box::new(agent_in),
            stdout: Box::new(agent_out),
            stderr: Box::new(std::io::empty()),
            control: Box::new(Ended),
        })
    });
    (spawner, started, heard_lines)
}

/// Upload `bytes` as the file `name` of type `media`; answers the attachment's id.
fn attach(chat: &Chat, id: &str, name: &str, media: &str, bytes: &[u8]) -> String {
    let view = chat
        .upload(id, name, media, Some(bytes.len() as u64), &mut &bytes[..])
        .expect("the upload is kept");
    view["id"].as_str().expect("an id").to_owned()
}

/// The lines the agent heard, once `count` have arrived.
fn heard(lines: &Arc<Mutex<Vec<String>>>, count: usize) -> Vec<Value> {
    for _ in 0..500 {
        if lines.lock().unwrap().len() >= count {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    lines
        .lock()
        .unwrap()
        .iter()
        .map(|l| serde_json::from_str(l).expect("the agent heard JSON"))
        .collect()
}

#[test]
fn a_reviewer_is_handed_the_texts_and_works_in_an_empty_folder_without_tools() {
    use nightshift_application::app::told::{Of, Scope, Told};
    let computer = Computer::new("review-texts");
    computer.install_all();
    let rule = "Always answer in short words.";
    let rules = computer.home().join(".claude").join("CLAUDE.md");
    std::fs::create_dir_all(rules.parent().expect("a folder")).expect("the folder is made");
    std::fs::write(&rules, format!("{rule}\n")).expect("the rules are written");
    let (inner, started, lines) = hearing_spawner();
    let folders = Arc::new(Mutex::new(Vec::new()));
    let seen = Arc::clone(&folders);
    let spawner: Spawner = Arc::new(move |command, args, cwd, env| {
        seen.lock().unwrap().push(cwd.to_path_buf());
        inner(command, args, cwd, env)
    });
    let chat = chat_with(spawner, &computer);
    let seat = Seat::parse("claude").expect("a seat");
    let about = chat
        .start(&seat, Purpose::Assistant, None)
        .expect("a session");
    let scope = Scope {
        of: Of::Session(about.id),
        every_agent: false,
    };
    let review = Told::new(&chat)
        .review(&scope, &seat, "Overlap", "en")
        .expect("the review starts");

    let handed = heard(&lines, 1)[0]["message"]["content"].to_string();
    assert!(handed.contains(rule), "{handed}");
    let args = started.lock().unwrap()[0].1.clone();
    assert_eq!(flag_value(&args, "--tools").as_deref(), Some(""));
    assert!(!args.contains(&"--add-dir".to_owned()), "{args:?}");
    let folder = folders.lock().unwrap()[0].clone();
    let holds = std::fs::read_dir(&folder)
        .expect("the folder reads")
        .count();
    assert_eq!(holds, 0, "{} holds something", folder.display());
    // The person reads what was asked, not the whole of the texts again.
    let said = kept_of(&chat, &review, "message");
    assert!(!said[0].to_string().contains(rule), "{said:?}");
}

/// The kept events of a conversation of one kind, as JSON.
fn kept_of(chat: &Chat, id: &str, kind: &str) -> Vec<Value> {
    chat.detail(id).expect("the session reads")["events"]
        .as_array()
        .expect("events")
        .iter()
        .map(|e| e["event"].clone())
        .filter(|e| e["kind"] == kind)
        .collect()
}

#[test]
fn a_pasted_image_reaches_claude_as_an_image_and_one_past_its_limit_as_a_path() {
    let computer = Computer::new("attach-claude");
    computer.install_all();
    let (spawner, started, lines) = hearing_spawner();
    let chat = chat_with(spawner, &computer);
    let seat = Seat::parse("claude").expect("a seat");
    let id = chat
        .start(&seat, Purpose::Assistant, None)
        .expect("a session")
        .id;
    let png = b"\x89PNG\r\n\x1a\nnot really a picture";
    let pasted = attach(&chat, &id, "Screenshot 1.png", "image/png", png);
    let notes = attach(&chat, &id, "notes.txt", "text/plain", b"line one\n");
    chat.say_with(&id, "what is this?", &[pasted.clone(), notes.clone()], true)
        .expect("it is sent");
    let message = &heard(&lines, 1)[0]["message"]["content"];
    assert_eq!(message[1]["type"], "image");
    assert_eq!(message[1]["source"]["media_type"], "image/png");
    assert_eq!(
        message[1]["source"]["data"],
        nightshift_domain::base64::encode(png)
    );
    // The dropped file goes as a path the agent reads, in the folder it was given to read.
    let folder = computer.root.join("app/attachments").join(&id);
    let words = message[0]["text"].as_str().unwrap();
    let kept_notes = folder.join(&notes).join("notes.txt");
    assert!(
        words.contains(&format!("notes.txt (file): {}", kept_notes.display())),
        "{words}"
    );
    assert_eq!(std::fs::read(&kept_notes).unwrap(), b"line one\n");
    let (_, args, _) = started.lock().unwrap()[0].clone();
    assert_eq!(
        flag_value(&args, "--add-dir"),
        Some(folder.display().to_string())
    );
    // The conversation keeps how each went, never the image itself.
    let attached = kept_of(&chat, &id, "attachments");
    assert_eq!(attached.len(), 1);
    assert_eq!(attached[0]["items"][0]["delivery"], "image");
    assert_eq!(attached[0]["items"][1]["delivery"], "path");
    assert!(!attached[0]
        .to_string()
        .contains(&nightshift_domain::base64::encode(png)));

    // An image larger than the host takes inside a message goes by its path instead.
    let limit = hosts::field("claude", "CHAT_IMAGE_BYTES")
        .and_then(|v| v.parse::<u64>().ok())
        .expect("claude names its image limit");
    let large = vec![0_u8; usize::try_from(limit / 4 * 3 + 3).unwrap()];
    let view = chat
        .upload(&id, "big.png", "image/png", None, &mut &large[..])
        .expect("the upload is kept");
    assert_eq!(view["delivery"], "path");
    let big = view["id"].as_str().unwrap().to_owned();
    chat.send_with(&id, "and this one?", &[big])
        .expect("it is sent");
    let second = &heard(&lines, 2)[1]["message"]["content"];
    assert!(
        second.is_string(),
        "no image block for an image past the host's limit: {second}"
    );
    assert!(second.as_str().unwrap().contains("big.png (file): "));
}

#[test]
fn a_limit_the_person_set_is_applied_and_named_and_nothing_past_it_is_kept() {
    use nightshift_application::system::app_store::{AppStore, SETTINGS};
    let computer = Computer::new("attach-limit");
    computer.install_all();
    let (spawner, _) = recording_spawner();
    let chat = chat_with(spawner, &computer);
    let id = probe_session(&chat);
    let set_limit = |bytes: u64| {
        AppStore::open(&computer.root.join("app"))
            .expect("the store opens")
            .set_preference(
                SETTINGS,
                &json!({ "attachments": { "maxBytes": bytes } }).to_string(),
            )
            .expect("the limit is set");
    };
    set_limit(1024);
    let over = vec![7_u8; 2048];
    // Refused from the size the request announced, and from the bytes when it announced none.
    for announced in [Some(2048), None] {
        let refused = chat.upload(&id, "big.log", "text/plain", announced, &mut &over[..]);
        let Err(ChatError::TooLarge(view)) = refused else {
            panic!("an upload past the limit was taken: {refused:?}");
        };
        assert_eq!(
            view["refusal"],
            json!({ "code": "person-limit", "limit": 1024 })
        );
        assert_eq!(view["name"], "big.log");
    }
    let folder = computer.root.join("app/attachments").join(&id);
    let left: Vec<_> = std::fs::read_dir(&folder).map_or_else(
        |_| Vec::new(),
        |d| d.map_while(Result::ok).map(|e| e.path()).collect(),
    );
    assert!(left.is_empty(), "a refused upload left {left:?}");
    // Within the limit it is kept; once the limit is lowered past it, it cannot go.
    let fits = attach(&chat, &id, "small.log", "text/plain", &over[..1000]);
    set_limit(500);
    let refused = chat.say_with(&id, "here", std::slice::from_ref(&fits), true);
    let Err(ChatError::Refused(views)) = refused else {
        panic!("a message past the limit went: {refused:?}");
    };
    assert_eq!(
        views[0]["refusal"],
        json!({ "code": "person-limit", "limit": 500 })
    );
    assert!(
        received(&id).is_empty(),
        "nothing of the message reached the agent"
    );
    assert!(
        kept_of(&chat, &id, "message").is_empty(),
        "nothing of it entered the conversation"
    );
}

#[test]
fn a_queued_attachment_waits_with_its_message_through_a_restart_and_a_missing_one_holds_it() {
    use nightshift_application::app::chat::line::LineChange;
    let computer = Computer::new("attach-line");
    computer.install_all();
    let (spawner, _) = recording_spawner();
    let chat = chat_with(spawner, &computer);
    let id = probe_session(&chat);
    chat.say(&id, "one").expect("it is sent");
    let notes = attach(&chat, &id, "notes.txt", "text/plain", b"notes");
    let plan = attach(&chat, &id, "plan.txt", "text/plain", b"plan");
    assert!(chat
        .say_with(&id, "two", std::slice::from_ref(&notes), true)
        .expect("it waits"));
    assert!(chat
        .say_with(&id, "three", std::slice::from_ref(&plan), true)
        .expect("it waits"));
    assert!(chat.say(&id, "four").expect("it waits"));
    drop(chat);
    run_by(&computer.root.join("app"), GONE_APP);

    let (again_spawner, _) = recording_spawner();
    let again = chat_with(again_spawner, &computer);
    again.load().expect("the sessions load");
    let line = again.line(&id).expect("the line reads");
    let carried: Vec<Vec<String>> = line
        .messages
        .iter()
        .map(|m| m.attachments.clone())
        .collect();
    assert_eq!(carried, [vec![notes.clone()], vec![plan.clone()], vec![]]);
    let shown = again.line_view(&id, &line);
    assert_eq!(shown["messages"][0]["attachments"][0]["name"], "notes.txt");
    assert_eq!(shown["messages"][0]["attachments"][0]["present"], true);

    // The plan's file is gone by the time its turn comes.
    let kept_at = |attachment: &str, name: &str| {
        computer
            .root
            .join("app/attachments")
            .join(&id)
            .join(attachment)
            .join(name)
    };
    std::fs::remove_file(kept_at(&plan, "plan.txt")).expect("the file is removed");
    again.send(&id, "back again").expect("it is sent");
    let agent = Arc::clone(hooks_of(&id).last().expect("the agent started again"));
    turn_ends(&agent);
    assert_eq!(
        received(&id).last(),
        Some(&(
            "send",
            format!(
                "two\n\nAttached:\n- notes.txt (file): {}",
                kept_at(&notes, "notes.txt").display()
            )
        ))
    );
    turn_ends(&agent);
    // Three is held and four waits behind it: nothing overtakes it, and nothing of it went.
    let line = again.line(&id).expect("the line reads");
    assert_eq!(
        waiting(&again, &id),
        [("three", "held"), ("four", "waiting")].map(|(t, s)| (t.to_owned(), s.to_owned()))
    );
    let shown = again.line_view(&id, &line);
    assert_eq!(shown["messages"][0]["attachments"][0]["present"], false);
    assert_eq!(
        shown["messages"][0]["attachments"][0]["refusal"]["code"],
        "missing"
    );
    assert!(!received(&id)
        .iter()
        .any(|(_, text)| text.starts_with("three")));

    // The person takes the missing file off: it goes once, and four after it.
    again
        .change_line(
            &id,
            LineChange::Edit {
                id: line.messages[0].id.clone(),
                text: "three".into(),
                attachments: Some(Vec::new()),
            },
            Some(line.revision),
        )
        .expect("the edit is kept");
    turn_ends(&agent);
    turn_ends(&agent);
    let sent: Vec<String> = received(&id).into_iter().map(|(_, text)| text).collect();
    assert_eq!(
        sent.iter().filter(|t| t.as_str() == "three").count(),
        1,
        "{sent:?}"
    );
    assert_eq!(sent.last().map(String::as_str), Some("four"));
    assert_eq!(waiting(&again, &id), []);
}

#[test]
fn a_projects_record_goes_by_its_own_path_and_only_from_its_records_folder() {
    let computer = Computer::new("attach-record");
    computer.install_all();
    let project_id = project_with_a_run(&computer);
    let receipts = computer
        .root
        .join("harbor/.nightshift/shifts/night/receipts");
    std::fs::create_dir_all(&receipts).unwrap();
    std::fs::write(
        receipts.join("1-keep-the-heading.md"),
        "# 1. Keep the heading.\n",
    )
    .unwrap();
    std::fs::write(computer.root.join("harbor/secret.env"), "TOKEN=1").unwrap();
    let (spawner, _) = recording_spawner();
    let chat = chat_with(spawner, &computer);
    let seat = Seat::parse("probe-host").expect("a seat");
    let id = chat
        .start(&seat, Purpose::Plan, Some(project_id))
        .expect("a session")
        .id;
    let receipt = chat
        .attach_record(
            &id,
            "receipt",
            ".nightshift/shifts/night/receipts/1-keep-the-heading.md",
            Some("Night: 1. Keep\n the heading."),
        )
        .expect("the receipt is attached");
    assert_eq!(
        (receipt["kind"].clone(), receipt["record"].clone()),
        (json!("record"), json!("receipt"))
    );
    assert_eq!(receipt["delivery"], "path");
    let evidence = chat
        .attach_record(&id, "evidence", "shifts/night", None)
        .expect("a folder is attached");
    assert_eq!(evidence["bytes"], 0);
    for outside in ["../secret.env", ".nightshift/../secret.env", "/etc/hosts"] {
        assert!(
            matches!(
                chat.attach_record(&id, "receipt", outside, None),
                Err(ChatError::Unknown(_))
            ),
            "{outside} was attached"
        );
    }
    let ids = [
        receipt["id"].as_str().unwrap().to_owned(),
        evidence["id"].as_str().unwrap().to_owned(),
    ];
    chat.say_with(&id, "", &ids, true)
        .expect("a message of records alone is sent");
    let words = received(&id)[0].1.clone();
    let real = receipts
        .join("1-keep-the-heading.md")
        .canonicalize()
        .unwrap();
    assert!(
        words.contains(&format!(
            "Night: 1. Keep the heading. (the project's receipt): {}",
            real.display()
        )),
        "{words}"
    );
    assert_eq!(evidence["name"], "night");
    // The assistant has no project, so it carries no project's records.
    let assistant = probe_session(&chat);
    assert!(matches!(
        chat.attach_record(
            &assistant,
            "receipt",
            "shifts/night/receipts/1-keep-the-heading.md",
            None
        ),
        Err(ChatError::Invalid(_))
    ));
}

#[test]
fn an_attachment_taken_off_before_sending_leaves_nothing_and_one_in_the_line_stays() {
    let computer = Computer::new("attach-detach");
    computer.install_all();
    let (spawner, _) = recording_spawner();
    let chat = chat_with(spawner, &computer);
    let id = probe_session(&chat);
    let draft = attach(&chat, &id, "draft.txt", "text/plain", b"draft");
    let folder = computer.root.join("app/attachments").join(&id).join(&draft);
    assert!(folder.is_dir());
    chat.detach(&id, &draft).expect("it is taken off");
    assert!(!folder.exists());
    assert!(matches!(
        chat.say_with(&id, "x", &[draft], true),
        Err(ChatError::Unknown(_))
    ));
    // One a waiting message carries is not taken off under it.
    chat.say(&id, "busy").expect("it is sent");
    let held = attach(&chat, &id, "held.txt", "text/plain", b"held");
    assert!(chat
        .say_with(&id, "later", std::slice::from_ref(&held), true)
        .expect("it waits"));
    assert!(matches!(
        chat.detach(&id, &held),
        Err(ChatError::Invalid(_))
    ));
    // Another conversation cannot name it.
    let other = probe_session(&chat);
    assert!(matches!(
        chat.say_with(&other, "x", &[held], true),
        Err(ChatError::Unknown(_))
    ));
}

/// A waiting plan held in memory, written only from its current revision and one writer at a
/// time, each write slow enough that two editors overlap.
struct MemoryPlans {
    text: Mutex<String>,
    decided: Mutex<Vec<String>>,
    writing: Mutex<()>,
}

impl MemoryPlans {
    fn new(text: &str) -> Arc<Self> {
        Arc::new(Self {
            text: Mutex::new(text.to_owned()),
            decided: Mutex::new(Vec::new()),
            writing: Mutex::new(()),
        })
    }
}

impl nightshift_application::app::council::PlanFiles for MemoryPlans {
    fn identity(&self, _: &Path, key: &str) -> Result<Option<String>, String> {
        Ok(Some(key.to_owned()))
    }

    fn key_of(&self, _: &Path, identity: &str) -> Result<Option<String>, String> {
        Ok(Some(identity.to_owned()))
    }

    fn title(&self, _: &Path, key: &str) -> Result<Option<String>, String> {
        let text = self.text.lock().unwrap();
        Ok(Some(nightshift_domain::punch::shift_name_or(&text, key)))
    }

    fn read(
        &self,
        _: &Path,
        _: &str,
    ) -> Result<nightshift_application::app::council::PlanText, String> {
        let text = self.text.lock().unwrap().clone();
        Ok(nightshift_application::app::council::PlanText {
            revision: nightshift_application::planning::plan_record::revision(&text),
            text,
        })
    }

    fn write(
        &self,
        project: &Path,
        key: &str,
        base: &str,
        next: &str,
    ) -> Result<nightshift_application::app::council::Written, String> {
        use nightshift_application::app::council::Written;
        let _held = self.writing.lock().unwrap();
        std::thread::sleep(Duration::from_millis(50));
        let now = self.read(project, key)?;
        if now.revision != base {
            return Ok(Written::Stale(now));
        }
        next.clone_into(&mut self.text.lock().unwrap());
        Ok(Written::Saved(
            nightshift_application::planning::plan_record::revision(next),
        ))
    }

    fn decide(&self, _: &Path, _: &str, _: &str, note: &str) -> Result<(), String> {
        self.decided.lock().unwrap().push(note.to_owned());
        Ok(())
    }
}

const COUNCIL_PLAN: &str = "# Punch List — night\n\n## Shift contract\n\n- Work.\n\n## Items\n\n- [ ] **1. Keep the heading.** <!-- id: aa11 -->\n";

/// Each participant's agent answers what it is sent with `reply`, reporting `tokens` used after
/// each turn, until the test ends. An empty reply is a turn that failed.
fn answering(
    sessions: Vec<(String, String)>,
    tokens: u64,
    reply: impl Fn(&str, &str) -> String + Send + Sync + 'static,
) -> Arc<std::sync::atomic::AtomicBool> {
    use nightshift_domain::chat::{ContextReport, Event};
    let done = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let stop = Arc::clone(&done);
    let reply = Arc::new(reply);
    std::thread::spawn(move || {
        let mut answered: BTreeMap<String, usize> = BTreeMap::new();
        while !stop.load(std::sync::atomic::Ordering::SeqCst) {
            for (session, label) in &sessions {
                let got = received(session);
                let seen = answered.entry(session.clone()).or_insert(0);
                while *seen < got.len() {
                    let prompt = got[*seen].1.clone();
                    *seen += 1;
                    let Some(hooks) = hooks_of(session).last().cloned() else {
                        continue;
                    };
                    let text = reply(label, &prompt);
                    let is_error = text.is_empty();
                    if !is_error {
                        (hooks.event)(Event::Message {
                            assistant: true,
                            text,
                        });
                    }
                    (hooks.event)(Event::Context {
                        report: ContextReport {
                            used: Some(tokens),
                            window: None,
                            model: None,
                            parts: vec![("session-total", tokens * u64::try_from(*seen).unwrap())],
                        },
                        settled: true,
                    });
                    (hooks.event)(Event::TurnEnd {
                        is_error,
                        text: String::new(),
                    });
                }
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    });
    done
}

use std::collections::{BTreeMap, BTreeSet};

use nightshift_application::app::council::{
    CouncilError, Councils, Joining, Message, NsPlans, PlanFiles,
};
use nightshift_domain::council::Action;

/// A council's app over `computer`, its plans in memory.
fn councils_on(
    computer: &Computer,
    plans: Arc<impl PlanFiles + 'static>,
) -> (Arc<Chat>, Arc<Councils>) {
    let (spawner, _) = recording_spawner();
    let chat = chat_with(spawner, computer);
    let councils = Councils::new(&chat, Arc::new(NoScreens), computer.root.join("app"), plans);
    (chat, councils)
}

fn seated(seat: &str, label: Option<&str>) -> Joining {
    Joining {
        seat: Seat::parse(seat).expect("a seat"),
        label: label.map(str::to_owned),
        groups: Vec::new(),
        context: None,
        character: None,
    }
}

/// The council's participants: session and label, in order.
fn members(councils: &Councils, id: &str) -> Vec<(String, String)> {
    councils.detail(id).expect("the council reads")["participants"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| {
            (
                p["sessionId"].as_str().unwrap().to_owned(),
                p["label"].as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

fn settled(councils: &Councils, id: &str) -> Value {
    for _ in 0..2000 {
        let d = councils.detail(id).expect("the council reads");
        if d["council"]["busy"] == false {
            return d;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("the council's round never ended")
}

fn owner(text: &str) -> Message {
    Message {
        text: text.to_owned(),
        action: Action::Ask,
        to: None,
        by: "owner".to_owned(),
    }
}

fn answers(detail: &Value, independent: bool) -> Vec<(String, String)> {
    detail["entries"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["kind"] == "answered" && e["independent"] == independent)
        .map(|e| {
            (
                e["participant"].as_str().unwrap().to_owned(),
                e["text"].as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

#[test]
fn a_council_of_ten_across_hosts_answers_alone_first_and_then_sees_the_others() {
    let computer = Computer::new("council-ten");
    computer.install_all();
    let project = project_with_a_run(&computer);
    let (_chat, councils) = councils_on(&computer, MemoryPlans::new(COUNCIL_PLAN));
    let seats: Vec<Joining> = (0..10)
        .map(|n| match n % 3 {
            0 => seated("probe-host model alpha", None),
            1 => seated("probe-host model beta", None),
            _ => seated("probe-two model gamma", None),
        })
        .collect();
    let id = councils
        .start(&project, "night", &seats, None)
        .expect("the council starts");
    let all = members(&councils, &id);
    let labels: BTreeSet<&str> = all.iter().map(|(_, l)| l.as_str()).collect();
    assert_eq!(
        labels.len(),
        10,
        "ten participants, each with a name of its own: {labels:?}"
    );
    let done = answering(all.clone(), 10, |label, prompt| {
        if prompt.contains("Everyone has answered") {
            format!("{label} keeps its view.\nPosition: kept")
        } else {
            format!("first answer of {label}")
        }
    });
    councils
        .say(&id, &owner("Which store should the index use?"))
        .expect("it is asked");
    let detail = settled(&councils, &id);
    done.store(true, std::sync::atomic::Ordering::SeqCst);
    assert_eq!(answers(&detail, true).len(), 10);
    assert_eq!(
        answers(&detail, false).len(),
        10,
        "everyone took part in the exchange"
    );
    for (session, label) in &all {
        let got = received(session);
        // Its first message holds no other participant's first answer ...
        assert!(
            all.iter()
                .all(|(_, other)| !got[0].1.contains(&format!("first answer of {other}"))),
            "{label} saw another's answer first: {}",
            got[0].1
        );
        // ... and the exchange shows it every other one.
        let others = all.iter().filter(|(_, o)| o != label);
        for (_, other) in others {
            assert!(
                got[1].1.contains(&format!("first answer of {other}")),
                "{label} missed {other}"
            );
        }
    }
    let hosts: BTreeSet<&str> = detail["participants"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["seat"]["host"].as_str().unwrap())
        .collect();
    assert_eq!(hosts, BTreeSet::from([PROBE, PROBE_TWO]));
    assert!(
        detail["participants"]
            .as_array()
            .unwrap()
            .iter()
            .all(|p| p["usedTokens"].as_u64().is_some()),
        "usage shows per participant"
    );
}

#[test]
fn with_independent_answers_off_each_answer_sees_the_ones_before_it_and_manual_waits_for_the_owner()
{
    let computer = Computer::new("council-open");
    computer.install_all();
    let project = project_with_a_run(&computer);
    let (_chat, councils) = councils_on(&computer, MemoryPlans::new(COUNCIL_PLAN));
    let seats = [
        seated("probe-host model alpha", Some("Ana")),
        seated("probe-host model beta", Some("Bo")),
        seated("probe-two", Some("Cy")),
    ];
    let settings = json!({ "independentFirst": false, "pace": "sequential", "autonomy": "manual", "turns": [] });
    let id = councils
        .start(&project, "night", &seats, Some(&settings))
        .expect("it starts");
    let all = members(&councils, &id);
    let done = answering(all.clone(), 10, |label, _| format!("view of {label}"));
    councils.say(&id, &owner("Split the item?")).expect("asked");
    let detail = settled(&councils, &id);
    done.store(true, std::sync::atomic::Ordering::SeqCst);
    // One after another, each sees what was said before it.
    assert!(!received(&all[0].0)[0].1.contains("view of"));
    assert!(received(&all[1].0)[0].1.contains("view of Ana"));
    let third = &received(&all[2].0)[0].1;
    assert!(third.contains("view of Ana") && third.contains("view of Bo"));
    // Manual: no exchange until the owner directs one.
    assert_eq!(answers(&detail, false), Vec::<(String, String)>::new());
    assert!(all.iter().all(|(s, _)| received(s).len() == 1));
}

#[test]
fn a_participant_who_joins_late_is_told_what_its_context_setting_names() {
    let computer = Computer::new("council-join");
    computer.install_all();
    let project = project_with_a_run(&computer);
    let (_chat, councils) = councils_on(&computer, MemoryPlans::new(COUNCIL_PLAN));
    let seats = [
        seated("probe-host", Some("Ana")),
        seated("probe-two", Some("Bo")),
    ];
    let id = councils
        .start(&project, "night", &seats, None)
        .expect("it starts");
    let done = answering(members(&councils, &id), 10, |label, prompt| {
        if prompt.contains("Everyone has answered") {
            format!("second view of {label}\nPosition: changed")
        } else {
            format!("first view of {label}")
        }
    });
    councils.say(&id, &owner("Which order?")).expect("asked");
    settled(&councils, &id);
    done.store(true, std::sync::atomic::Ordering::SeqCst);
    let changes = councils
        .join(&id, &seated("probe-host model beta", Some("Cy")))
        .expect("Cy joins");
    let transcript = councils
        .join(
            &id,
            &Joining {
                context: Some(nightshift_domain::council::Context::Transcript),
                ..seated("probe-two", Some("Di"))
            },
        )
        .expect("Di joins");
    assert_ne!(changes, transcript);
    let late: Vec<(String, String)> = members(&councils, &id)
        .into_iter()
        .filter(|(_, l)| l == "Cy" || l == "Di")
        .collect();
    let done = answering(late.clone(), 10, |label, _| format!("late view of {label}"));
    councils
        .say(
            &id,
            &Message {
                to: Some(vec!["Cy".into(), "Di".into()]),
                ..owner("What did we miss?")
            },
        )
        .expect("asked");
    settled(&councils, &id);
    done.store(true, std::sync::atomic::Ordering::SeqCst);
    let told = |label: &str| {
        let session = &late.iter().find(|(_, l)| l == label).unwrap().0;
        received(session)[0].1.clone()
    };
    // The changes: each one's latest position; the transcript: every word.
    let cy = told("Cy");
    assert!(
        cy.contains("second view of Ana") && !cy.contains("first view of Ana"),
        "{cy}"
    );
    let di = told("Di");
    assert!(
        di.contains("second view of Ana") && di.contains("first view of Ana"),
        "{di}"
    );
}

#[test]
fn two_editors_take_the_lock_in_turn_and_the_stale_one_is_shown_the_newer_plan() {
    use nightshift_application::app::chat::SessionTools as _;
    let computer = Computer::new("council-edit");
    computer.install_all();
    let project = project_with_a_run(&computer);
    let plans = MemoryPlans::new(COUNCIL_PLAN);
    let (_chat, councils) = councils_on(&computer, Arc::clone(&plans));
    let seats = [
        seated("probe-host", Some("Ana")),
        seated("probe-two", Some("Bo")),
        seated("probe-host model beta", Some("Cy")),
    ];
    let settings = json!({ "editing": { "mode": "named", "editors": ["Ana", "Bo"] }, "verifying": { "mode": "off", "count": 0, "verifiers": [] } });
    let id = councils
        .start(&project, "night", &seats, Some(&settings))
        .expect("it starts");
    let detail = councils.detail(&id).unwrap();
    let ids: Vec<String> = detail["participants"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["id"].as_str().unwrap().to_owned())
        .collect();
    let sessions = members(&councils, &id);
    let read = nightshift_application::planning::plan_record::revision(COUNCIL_PLAN);
    let edit = |who: String, words: &'static str| {
        let (councils, id, read) = (Arc::clone(&councils), id.clone(), read.clone());
        std::thread::spawn(move || {
            councils.edit_plan(
                &id,
                &who,
                &read,
                &[nightshift_domain::council::Replace {
                    find: "- Work.".into(),
                    replace: words.into(),
                }],
            )
        })
    };
    let (a, b) = (
        edit(ids[0].clone(), "- Work carefully."),
        edit(ids[1].clone(), "- Work fast."),
    );
    let (a, b) = (a.join().unwrap(), b.join().unwrap());
    let (won, lost) = if a.is_ok() { (a, b) } else { (b, a) };
    let now = plans.text.lock().unwrap().clone();
    let newer = won.expect("one edit is written");
    let refused = lost.expect_err("the other was made on the older revision");
    assert!(
        refused.contains(&format!("moved on to revision {newer}")),
        "{refused}"
    );
    assert!(
        refused.contains(&now),
        "the stale editor is shown the plan as it stands"
    );
    assert!(
        now.contains("- Work carefully.") != now.contains("- Work fast."),
        "exactly one edit landed: {now}"
    );
    let edited: Vec<Value> = councils.detail(&id).unwrap()["entries"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["kind"] == "edited")
        .cloned()
        .collect();
    assert_eq!(edited.iter().filter(|e| e["to"].is_null()).count(), 1);
    // Who edits now is who the settings say now, also when its conversation began before that.
    let tries = |seat: usize, from: &str, find: &str, words: &str| {
        let (session, _) = &sessions[seat];
        let offered = councils.tools(session);
        assert!(offered.iter().any(|t| t["name"] == "council_plan_edit"));
        let args = json!({ "revision": from, "edits": [{ "find": find, "replace": words }] });
        councils
            .call(session, "council_plan_edit", args.as_object().unwrap())
            .unwrap()
    };
    let gives = |editing: Value| {
        councils
            .change(&id, &json!({ "editing": editing }))
            .unwrap();
    };
    assert!(tries(2, &newer, "- Work", "- Think").is_err());
    gives(json!({ "mode": "one", "editors": ["Cy"] }));
    assert!(tries(0, &newer, "- Work", "- Think").is_err());
    let latest = tries(2, &newer, "- Work", "- Think").expect("Cy edits now");
    gives(json!({ "mode": "owner", "editors": [] }));
    let latest = latest["revision"].as_str().unwrap();
    assert!(tries(2, latest, "- Think", "- Rest").is_err());
}

#[test]
fn an_edit_of_the_plan_that_is_not_whole_writes_nothing_of_the_call() {
    use nightshift_application::app::chat::SessionTools as _;
    let computer = Computer::new("council-half-edit");
    computer.install_all();
    let project = project_with_a_run(&computer);
    let plans = MemoryPlans::new(COUNCIL_PLAN);
    let (_chat, councils) = councils_on(&computer, Arc::clone(&plans));
    let settings = json!({ "editing": { "mode": "one", "editors": ["Ana"] } });
    let ana = seated("probe-host", Some("Ana"));
    let id = councils
        .start(&project, "night", &[ana], Some(&settings))
        .expect("the council starts");
    let (session, _) = &members(&councils, &id)[0];
    let args = json!({
        "revision": nightshift_application::planning::plan_record::revision(COUNCIL_PLAN),
        "edits": [{ "find": "- Work.", "replace": "- Rest." }, { "find": "Items" }],
    });
    let said = councils.call(session, "council_plan_edit", args.as_object().unwrap());
    assert!(matches!(said, Some(Err(_))), "{said:?}");
    assert_eq!(*plans.text.lock().unwrap(), COUNCIL_PLAN);
}

/// A round the app closed in is over, and says so, when the app opens again: whoever was asked and
/// gave no answer is named, and is told who it is with its next question.
#[test]
fn a_council_round_the_app_closed_in_says_who_gave_no_answer() {
    let computer = Computer::new("council-closed");
    computer.install_all();
    let project = project_with_a_run(&computer);
    let plans = MemoryPlans::new(COUNCIL_PLAN);
    let (_chat, councils) = councils_on(&computer, Arc::clone(&plans));
    let ana = seated("probe-host", Some("Ana"));
    let id = councils
        .start(&project, "night", &[ana], None)
        .expect("the council starts");
    councils.say(&id, &owner("Ship it?")).expect("it is asked");
    let (session, _) = members(&councils, &id).remove(0);
    while received(&session).is_empty() {
        std::thread::sleep(Duration::from_millis(5));
    }

    let (chat, councils) = councils_on(&computer, plans);
    chat.load().expect("the conversations load");
    councils.load().expect("the councils load");
    let kinds = |councils: &Councils| -> Vec<String> {
        settled(councils, &id)["entries"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| e["kind"].as_str().unwrap().to_owned())
            .collect()
    };
    assert_eq!(kinds(&councils), ["asked", "unanswered"]);
    let before = received(&session).len();
    councils.say(&id, &owner("And now?")).expect("it is asked");
    while received(&session).len() == before {
        std::thread::sleep(Duration::from_millis(5));
    }
    let asked = &received(&session)[before].1;
    assert!(
        asked.contains("Ana") && asked.contains("And now?"),
        "{asked}"
    );
}

/// What the person writes with a participant alone, and what waits behind it, is answered first and
/// stays between the two: the council's question goes after it, and only its own answer is kept.
#[test]
fn a_council_asks_a_participant_once_the_persons_own_turns_with_it_are_over() {
    use nightshift_domain::chat::Event;
    let computer = Computer::new("council-aside");
    computer.install_all();
    let project = project_with_a_run(&computer);
    let (chat, councils) = councils_on(&computer, MemoryPlans::new(COUNCIL_PLAN));
    let ana = seated("probe-host", Some("Ana"));
    let id = councils
        .start(&project, "night", &[ana], None)
        .expect("the council starts");
    let (session, _) = members(&councils, &id).remove(0);
    chat.say(&session, "between us").expect("it is sent");
    chat.say(&session, "and this").expect("it waits");
    councils.say(&id, &owner("Ship it?")).expect("it is asked");

    for (n, (asked, answer)) in [
        ("between us", "a private word"),
        ("and this", "another one"),
        ("Ship it?", "yes, ship it"),
    ]
    .into_iter()
    .enumerate()
    {
        while received(&session).len() == n {
            std::thread::sleep(Duration::from_millis(5));
        }
        // Long enough for a question that does not wait to arrive too.
        std::thread::sleep(Duration::from_millis(50));
        let handed = received(&session);
        assert_eq!(handed.len(), n + 1, "one turn at a time: {handed:?}");
        assert!(handed[n].1.contains(asked), "{handed:?}");
        let agent = Arc::clone(hooks_of(&session).last().expect("its agent"));
        (agent.event)(Event::Message {
            assistant: true,
            text: answer.to_owned(),
        });
        turn_ends(&agent);
    }
    let said: Vec<String> = answers(&settled(&councils, &id), true)
        .into_iter()
        .map(|(_, text)| text)
        .collect();
    assert_eq!(said, ["yes, ship it"]);
}

#[test]
fn a_record_of_a_newer_version_does_not_keep_the_app_from_opening() {
    use nightshift_application::system::app_store::{AppStore, Records};
    let computer = Computer::new("newer-record");
    computer.install_all();
    let kept = probe_session(&opened(&computer));
    let store = AppStore::open(&computer.root.join("app")).expect("the store opens");
    let newer = r#"{"summary":{"id":"newer","purpose":"not-known-yet"}}"#;
    store.put_session("newer", newer).expect("kept");
    store.put(Records::Councils, "newer", "{}").expect("kept");

    let (chat, councils) = councils_on(&computer, MemoryPlans::new(COUNCIL_PLAN));
    chat.load().expect("the conversations load");
    councils.load().expect("the councils load");
    assert!(chat.session(&kept).is_ok());
    let records = store.sessions().expect("they read");
    assert!(records.iter().any(|(_, record)| record == newer));
}

#[test]
fn a_council_whose_editor_left_is_edited_by_the_first_who_stays() {
    let computer = Computer::new("council-editor-left");
    computer.install_all();
    let project = project_with_a_run(&computer);
    let (_chat, councils) = councils_on(&computer, MemoryPlans::new(COUNCIL_PLAN));
    let seats = [
        seated("probe-host", Some("Ana")),
        seated("probe-two", Some("Bo")),
    ];
    let settings = json!({ "editing": { "mode": "one", "editors": ["Bo"] } });
    let id = councils
        .start(&project, "night", &seats, Some(&settings))
        .expect("it starts");
    let who = || {
        let detail = councils.detail(&id).unwrap();
        let all = detail["participants"].as_array().unwrap().clone();
        all.iter()
            .map(|p| (p["id"].as_str().unwrap().to_owned(), p["edits"] == true))
            .collect::<Vec<_>>()
    };
    assert_eq!(who().iter().map(|p| p.1).collect::<Vec<_>>(), [false, true]);
    councils.leave(&id, &who()[1].0).expect("Bo leaves");
    assert_eq!(who().iter().map(|p| p.1).collect::<Vec<_>>(), [true, false]);
    // With nobody to make it, a change to the plan is refused before anyone is asked.
    let only_me = json!({ "editing": { "mode": "owner", "editors": [] } });
    councils.change(&id, &only_me).unwrap();
    let apply = Message {
        text: "Shorten it.".into(),
        by: "me".into(),
        action: Action::Apply,
        to: None,
    };
    let refused = councils.say(&id, &apply).expect_err("nobody edits");
    assert!(matches!(refused, CouncilError::Invalid(why) if why.contains("edits the plan")));
}

#[test]
fn a_verifier_reads_the_edited_plan_back_and_its_report_names_what_was_missed() {
    let computer = Computer::new("council-verify");
    computer.install_all();
    let project = project_with_a_run(&computer);
    let plans = MemoryPlans::new(COUNCIL_PLAN);
    let (_chat, councils) = councils_on(&computer, plans);
    let seats = [
        seated("probe-host", Some("Ana")),
        seated("probe-two", Some("Bo")),
    ];
    let id = councils
        .start(&project, "night", &seats, None)
        .expect("it starts");
    let all = members(&councils, &id);
    let done = answering(all.clone(), 10, |label, prompt| {
        if prompt.contains("Agreed, Put in, Missed") {
            format!("Agreed: the heading. Missed: the rollback step. ({label})")
        } else {
            format!("{label} agrees.\nPosition: kept")
        }
    });
    councils
        .say(&id, &owner("Add a rollback step."))
        .expect("asked");
    settled(&councils, &id);
    let editor = councils.detail(&id).unwrap()["participants"][0]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let rev = nightshift_application::planning::plan_record::revision(COUNCIL_PLAN);
    councils
        .edit_plan(
            &id,
            &editor,
            &rev,
            &[nightshift_domain::council::Replace {
                find: "- Work.".into(),
                replace: "- Work, then roll back.".into(),
            }],
        )
        .expect("the edit is written");
    let mut report = None;
    for _ in 0..1000 {
        report = councils.detail(&id).unwrap()["entries"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["kind"] == "verified")
            .cloned();
        if report.is_some() {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    done.store(true, std::sync::atomic::Ordering::SeqCst);
    let report = report.expect("the edit was read back");
    assert!(report["text"]
        .as_str()
        .unwrap()
        .contains("Missed: the rollback step"));
    let bo = councils.detail(&id).unwrap()["participants"][1]["id"].clone();
    assert_eq!(
        report["participant"], bo,
        "the other participant, not the editor, read it back"
    );
    let verifier = received(&all[1].0).last().unwrap().1.clone();
    assert!(verifier.contains("Agreed, Put in, Missed"));
}

#[test]
fn a_participant_whose_turn_fails_is_said_to_give_no_answer_and_nobody_waits_for_it() {
    let computer = Computer::new("council-unanswered");
    computer.install_all();
    let project = project_with_a_run(&computer);
    let (_chat, councils) = councils_on(&computer, MemoryPlans::new(COUNCIL_PLAN));
    let id = councils
        .start(
            &project,
            "night",
            &[
                seated("probe-host model alpha", Some("Ada")),
                seated("probe-two model gamma", Some("Bo")),
            ],
            None,
        )
        .expect("the council starts");
    let done = answering(members(&councils, &id), 10, |label, _| {
        if label == "Bo" {
            String::new()
        } else {
            "Use one file.".to_owned()
        }
    });
    councils
        .say(&id, &owner("Which store?"))
        .expect("it is asked");
    let detail = settled(&councils, &id);
    done.store(true, std::sync::atomic::Ordering::SeqCst);
    let bo = detail["participants"][1]["id"].clone();
    let missed: Vec<&Value> = detail["entries"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["kind"] == "unanswered")
        .collect();
    assert_eq!(missed.len(), 1, "{missed:?}");
    assert_eq!(missed[0]["participant"], bo);
    assert_eq!(answers(&detail, true).len(), 1);
    assert!(
        answers(&detail, false).is_empty(),
        "one answer alone leaves nothing to exchange"
    );
}

#[test]
fn a_council_whose_second_seat_is_refused_leaves_no_conversation_behind() {
    let computer = Computer::new("council-refused");
    computer.install_all();
    let project = project_with_a_run(&computer);
    let (chat, councils) = councils_on(&computer, MemoryPlans::new(COUNCIL_PLAN));
    let start = |second: Joining, settings: Value| {
        councils.start(
            &project,
            "night",
            &[seated("probe-host model alpha", Some("Ada")), second],
            Some(&settings),
        )
    };
    let no_agent = start(seated("no-such-host", Some("Bo")), json!({})).unwrap_err();
    assert!(
        format!("{no_agent:?}").contains("participant 2: "),
        "{no_agent:?}"
    );
    let nobody = start(
        seated("probe-two model gamma", Some("Bo")),
        json!({ "editing": { "mode": "named", "editors": ["Zoe"] } }),
    )
    .unwrap_err();
    assert!(
        format!("{nobody:?}")
            .contains("no participant is called Zoe: the participants are Ada, Bo"),
        "{nobody:?}"
    );
    assert_eq!(
        chat.list(),
        [] as [nightshift_application::app::chat::Summary; 0]
    );
}

#[test]
fn a_warning_and_a_budget_apply_only_when_the_owner_sets_them_and_each_without_the_other() {
    let computer = Computer::new("council-usage");
    computer.install_all();
    let project = project_with_a_run(&computer);
    let (_chat, councils) = councils_on(&computer, MemoryPlans::new(COUNCIL_PLAN));
    let usage_after = |settings: Value| -> (Vec<Value>, Value) {
        let seats = [
            seated("probe-host", Some("Ana")),
            seated("probe-two", Some("Bo")),
        ];
        let id = councils
            .start(&project, "night", &seats, Some(&settings))
            .expect("it starts");
        let done = answering(members(&councils, &id), 500, |l, _| {
            format!("{l} answers\nPosition: kept")
        });
        councils.say(&id, &owner("One?")).expect("asked");
        settled(&councils, &id);
        let asked = councils.say(&id, &owner("Two?"));
        assert_eq!(
            asked.is_err(),
            settings["budgetTokens"].is_u64(),
            "nobody is left to ask once everyone is past the budget: {asked:?}"
        );
        let detail = settled(&councils, &id);
        done.store(true, std::sync::atomic::Ordering::SeqCst);
        let usage = detail["entries"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|e| e["kind"] == "usage")
            .cloned()
            .collect();
        (usage, detail)
    };
    let (none, detail) = usage_after(json!({}));
    assert!(none.is_empty(), "no warning and no budget unless set");
    assert_eq!(answers(&detail, true).len(), 4);
    let (warned, detail) = usage_after(json!({ "warnAtTokens": 400 }));
    assert_eq!(warned.len(), 2, "one warning each: {warned:?}");
    assert!(warned.iter().all(|u| u["budget"] == false));
    assert_eq!(answers(&detail, true).len(), 4, "a warning stops nothing");
    let (spent, detail) = usage_after(json!({ "budgetTokens": 400 }));
    assert!(spent.iter().all(|u| u["budget"] == true) && spent.len() == 2);
    let id = detail["council"]["id"].as_str().unwrap();
    assert_eq!(
        answers(&detail, true).len(),
        2,
        "past its budget a participant is asked no more"
    );
    let states = || -> Vec<Value> {
        councils.detail(id).unwrap()["participants"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["state"].clone())
            .collect()
    };
    assert_eq!(states(), ["stopped", "stopped"]);
    // A larger budget lets them take turns again, and a smaller one stops them at once.
    councils
        .change(id, &json!({ "budgetTokens": 40_000 }))
        .expect("raised");
    assert_eq!(states(), ["idle", "idle"]);
    councils
        .change(id, &json!({ "budgetTokens": 400 }))
        .expect("lowered");
    assert_eq!(states(), ["stopped", "stopped"]);
}

#[test]
fn the_owners_decision_goes_on_the_plans_record_with_every_position() {
    let computer = Computer::new("council-decide");
    computer.install_all();
    let project = project_with_a_run(&computer);
    let plans = MemoryPlans::new(COUNCIL_PLAN);
    let (_chat, councils) = councils_on(&computer, Arc::clone(&plans));
    let seats = [
        seated("probe-host", Some("Ana")),
        seated("probe-two", Some("Bo")),
    ];
    let id = councils
        .start(&project, "night", &seats, None)
        .expect("it starts");
    let done = answering(members(&councils, &id), 10, |l, p| {
        if p.contains("Everyone has answered") {
            format!("{l} final\nPosition: kept")
        } else {
            format!("{l} first")
        }
    });
    let question = councils
        .say(&id, &owner("SQLite or Postgres?"))
        .expect("asked");
    settled(&councils, &id);
    done.store(true, std::sync::atomic::Ordering::SeqCst);
    councils
        .decide(&id, question, "owner", "Postgres.")
        .expect("decided");
    let note = plans.decided.lock().unwrap()[0].clone();
    assert!(
        note.contains("SQLite or Postgres?")
            && note.contains("Ana: Ana final")
            && note.contains("Bo: Bo final")
            && note.ends_with("decided: Postgres."),
        "{note}"
    );
    assert!(matches!(
        councils.decide(&id, 9, "owner", "x"),
        Err(CouncilError::Invalid(why))
            if why.contains("from 1 to 1")
    ));
}

#[test]
fn a_council_is_called_what_its_plan_is_called_now_as_a_plan_and_as_a_shift() {
    let computer = Computer::new("council-title");
    let project = project_with_a_run(&computer);
    let state = computer.root.join("harbor/.nightshift");
    let titled = |folder: &str, title: &str| {
        let list = COUNCIL_PLAN.replace("— night", &format!("— {title}"));
        lists::write_record(state.join(folder).join("punch-list.md"), list).unwrap();
    };
    let moved = |from: &str, to: &str| {
        std::fs::create_dir_all(state.join(to).parent().unwrap()).unwrap();
        std::fs::rename(state.join(from), state.join(to)).unwrap();
    };
    std::fs::create_dir_all(state.join("plans/evening/agents/builder-aa11/runtime")).unwrap();
    std::fs::write(
        state.join("plans/evening/.plan-id"),
        "id=1f2e3d4c5b6a7980\n",
    )
    .unwrap();
    titled("plans/evening", "First thoughts");
    let (_chat, councils) = councils_on(&computer, Arc::new(NsPlans));
    let id = councils
        .start(&project, "evening", &[], None)
        .expect("it starts");
    let called = || {
        let shown = councils.detail(&id).expect("it reads")["council"]["title"].clone();
        assert_eq!(councils.list(None)[0]["title"], shown);
        let by_identity = NsPlans.title(&computer.root.join("harbor"), "1f2e3d4c5b6a7980");
        (shown, by_identity.expect("it reads"))
    };
    let both = |title: &str| (json!(title), Some(title.to_owned()));
    titled("plans/evening", "Quiet evenings");
    assert_eq!(called(), both("Quiet evenings"));
    moved("plans/evening", "shifts/evening");
    assert_eq!(called(), both("Quiet evenings"));
    titled("shifts/evening", "Loud evenings");
    assert_eq!(called(), both("Loud evenings"));
    let agent = "shifts/evening/agents/builder-aa11/runtime/agent";
    std::fs::write(state.join(agent), "parent=evening\nitem=aa11\n").unwrap();
    moved("shifts/evening", "archive/2026-12-22-loud-evenings");
    assert_eq!(called(), both("Loud evenings"));
    std::fs::remove_dir_all(state.join("archive")).unwrap();
    assert_eq!(called(), (json!("First thoughts"), None));
}

use nightshift_application::app::characters::{change_in, CharacterError, Characters, Choice};
use nightshift_application::app::skills::{SkillError, Skills};
use nightshift_domain::character::{Scope, NO_CHARACTER};

/// The whole app over `computer`: conversations, councils with their plans in memory, and the
/// person's characters.
fn characters_on(computer: &Computer) -> (Arc<Chat>, Arc<Councils>, Arc<Characters>) {
    let (chat, councils, characters, _skills) = skills_on(computer);
    (chat, councils, characters)
}

/// The same, with the person's skills.
fn skills_on(computer: &Computer) -> (Arc<Chat>, Arc<Councils>, Arc<Characters>, Arc<Skills>) {
    let (chat, councils) = councils_on(computer, MemoryPlans::new(COUNCIL_PLAN));
    let app = computer.root.join("app");
    let skills = Skills::new(app.clone());
    let characters = Characters::new(&chat, &councils, &skills, app);
    characters.load().expect("the characters load");
    (chat, councils, characters, skills)
}

fn character(characters: &Characters, change: &Value) -> String {
    characters.create(change).expect("the character is made").id
}

fn choose(characters: &Characters, scope: Scope, target: Option<&str>, chosen: Option<&str>) {
    characters
        .choose(&Choice {
            scope,
            target: target.map(str::to_owned),
            council: None,
            character: chosen.map(str::to_owned),
        })
        .expect("the choice is kept");
}

/// The effective character of a session, as its summary carries it.
fn acting_of(chat: &Chat, id: &str) -> Value {
    chat.session(id).expect("the session").to_json()["character"].clone()
}

/// The names each character event of a session recorded, with its host, in order.
fn character_events(chat: &Chat, id: &str) -> Vec<(Option<String>, String)> {
    kept_of(chat, id, "character")
        .iter()
        .map(|e| {
            (
                e["name"].as_str().map(str::to_owned),
                e["host"].as_str().expect("a host").to_owned(),
            )
        })
        .collect()
}

fn brief_of(name: &str) -> String {
    format!("From here on you act as {name}.")
}

#[test]
fn a_session_with_no_character_runs_as_it_always_did() {
    let computer = Computer::new("characters-none");
    computer.install_all();
    let (chat, _councils, characters) = characters_on(&computer);
    // A character exists, but nothing chooses it.
    character(&characters, &json!({ "name": "Ada" }));
    let id = probe_session(&chat);
    assert_eq!(
        acting_of(&chat, &id),
        json!({ "character": null, "from": null })
    );
    chat.send(&id, "hello").expect("it is sent");
    assert_eq!(received(&id), [("send", "hello".to_owned())]);
    assert_eq!(character_events(&chat, &id), []);
    assert!(!chat
        .transcript(&id)
        .expect("it reads")
        .contains("acting as"));
}

#[test]
fn two_characters_on_the_same_seat_each_brief_their_own_session() {
    let computer = Computer::new("characters-two");
    computer.install_all();
    let (chat, _councils, characters) = characters_on(&computer);
    let ada = character(
        &characters,
        &json!({ "name": "Ada", "instructions": "Name the trade-offs.\n\nBe terse." }),
    );
    let bo = character(&characters, &json!({ "example": "tester" }));
    let (one, two) = (probe_session(&chat), probe_session(&chat));
    choose(&characters, Scope::Session, Some(&one), Some(&ada));
    choose(&characters, Scope::Session, Some(&two), Some(&bo));
    assert_eq!(
        acting_of(&chat, &one),
        json!({ "character": ada, "from": "session" })
    );
    chat.send(&one, "hello").expect("it is sent");
    chat.send(&two, "hello").expect("it is sent");
    assert_eq!(
        received(&one),
        [(
            "send",
            "From here on you act as Ada.\n\nName the trade-offs.\n\nBe terse.\n\nhello".to_owned()
        )]
    );
    assert_eq!(
        received(&two),
        [("send", format!("{}\n\nhello", brief_of("tester")))]
    );
    assert_eq!(
        character_events(&chat, &one),
        [(Some("Ada".to_owned()), PROBE.to_owned())]
    );
    assert_eq!(
        character_events(&chat, &two),
        [(Some("tester".to_owned()), PROBE.to_owned())]
    );
    // What the person said is kept as they said it; the brief went to the agent alone.
    assert_eq!(said(&chat, &one)[0].2, "hello");
    assert!(chat
        .transcript(&one)
        .expect("it reads")
        .contains("- acting as Ada · "));
}

/// A `SKILL.md` package in `folder`, with a file its instructions name.
fn skill_package(folder: &std::path::Path, key: &str, words: &str) {
    std::fs::create_dir_all(folder).expect("the package folder is made");
    std::fs::write(
        folder.join("SKILL.md"),
        format!("---\nname: {key}\ndescription: {words}\nlicense: MIT\n---\n\n# {key}\n\nFollow forms.md.\n"),
    )
    .expect("SKILL.md is written");
    std::fs::write(folder.join("forms.md"), "Fill every field.\n").expect("forms.md is written");
}

fn added_library(skills: &Skills, name: &str, path: &std::path::Path) -> String {
    skills
        .add_library(&json!({ "name": name, "path": path.to_string_lossy() }))
        .expect("the library is added")
}

fn skill_ref(source: &str, key: &str) -> nightshift_domain::skill::SkillRef {
    nightshift_domain::skill::SkillRef {
        source: source.to_owned(),
        key: key.to_owned(),
    }
}

/// Two libraries, Team and Other, each with a skill called pdf: their ids and Team's `SKILL.md`.
fn two_libraries(computer: &Computer, skills: &Skills) -> (String, String, std::path::PathBuf) {
    let team_folder = computer.root.join("libraries/team");
    let other_folder = computer.root.join("libraries/other");
    skill_package(&team_folder.join("skills/pdf"), "pdf", "Fill PDF forms.");
    skill_package(&other_folder.join("pdf"), "pdf", "Read PDFs aloud.");
    let team = added_library(skills, "Team", &team_folder);
    let other = added_library(skills, "Other", &other_folder);
    let file = std::fs::canonicalize(team_folder.join("skills/pdf/SKILL.md")).expect("it is there");
    (team, other, file)
}

#[test]
fn two_libraries_may_share_a_skill_name_and_each_is_known_by_its_source() {
    let computer = Computer::new("skills-two-libraries");
    computer.install_all();
    let (_chat, _councils, _characters, skills) = skills_on(&computer);
    let (team, other, _) = two_libraries(&computer, &skills);
    let listing = skills.list().expect("it lists");
    let pdfs: Vec<(&str, &str)> = listing["skills"]
        .as_array()
        .expect("skills")
        .iter()
        .filter(|s| s["key"] == "pdf")
        .map(|s| {
            (
                s["source"].as_str().unwrap(),
                s["description"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        pdfs,
        [
            (team.as_str(), "Fill PDF forms."),
            (other.as_str(), "Read PDFs aloud.")
        ]
    );
    let read = skills.get(&skill_ref(&other, "pdf")).expect("it reads");
    assert_eq!(read["instructions"], "# pdf\n\nFollow forms.md.");
}

#[test]
fn a_customized_library_skill_is_the_persons_own_and_leaves_its_library_and_other_characters_alone()
{
    let computer = Computer::new("skills-customized");
    computer.install_all();
    let (_chat, _councils, characters, skills) = skills_on(&computer);
    let (team, other, library_file) = two_libraries(&computer, &skills);
    let library_text = std::fs::read_to_string(&library_file).expect("it reads");
    let ada = character(
        &characters,
        &json!({ "name": "Ada", "skills": [{ "source": team, "key": "pdf", "enabled": true }] }),
    );
    let bo = character(
        &characters,
        &json!({ "name": "Bo", "skills": [
        { "source": team, "key": "pdf", "enabled": true },
        { "source": other, "key": "pdf", "enabled": false },
    ] }),
    );
    let mine = skills
        .customize(&json!({ "source": team, "key": "pdf", "as": "my-pdf" }))
        .expect("it is customized");
    assert_eq!(
        mine["origin"],
        json!({ "source": team, "sourceName": "Team", "key": "pdf" })
    );
    skills
        .change(
            &skill_ref("personal", "my-pdf"),
            &json!({ "instructions": "Fill every form twice." }),
        )
        .expect("it changes");
    characters
        .change(
            &ada,
            &json!({ "skills": [{ "source": "personal", "key": "my-pdf", "enabled": true }] }),
        )
        .expect("Ada takes her own copy");

    // Read again, the customization holds, and every file came with it.
    let reread = skills
        .get(&skill_ref("personal", "my-pdf"))
        .expect("it reads");
    assert_eq!(
        (
            reread["instructions"].as_str(),
            reread["description"].as_str()
        ),
        (Some("Fill every form twice."), Some("Fill PDF forms."))
    );
    let own_folder = std::path::PathBuf::from(reread["folder"].as_str().expect("a folder"));
    assert!(std::fs::read_to_string(own_folder.join("SKILL.md"))
        .expect("it reads")
        .contains("license: MIT"));
    assert_eq!(
        std::fs::read_to_string(own_folder.join("forms.md")).expect("it reads"),
        "Fill every field.\n"
    );
    // The library and the other character are as they were.
    assert_eq!(
        std::fs::read_to_string(&library_file).expect("it reads"),
        library_text
    );
    let book = characters.book().expect("it reads");
    let bo_now = book.find(&bo).expect("Bo is kept");
    let kept: Vec<(&str, bool)> = bo_now
        .skills
        .iter()
        .map(|s| (s.skill.source.as_str(), s.enabled))
        .collect();
    assert_eq!(kept, [(team.as_str(), true), (other.as_str(), false)]);
    // A library's skill is never changed in place.
    assert!(matches!(
        skills.change(&skill_ref(&team, "pdf"), &json!({ "instructions": "x" })),
        Err(SkillError::Invalid(_))
    ));
}

#[test]
fn each_agent_is_offered_its_characters_enabled_skills_once_with_where_to_read_them() {
    let computer = Computer::new("skills-offered");
    computer.install_all();
    let (chat, _councils, characters, skills) = skills_on(&computer);
    let (team, other, library_file) = two_libraries(&computer, &skills);
    let mine = skills
        .create(&json!({ "key": "my-pdf", "description": "Fill forms my way.", "instructions": "Twice." }))
        .expect("it is made");
    let own_file =
        std::path::Path::new(mine["folder"].as_str().expect("a folder")).join("SKILL.md");
    let ada = character(
        &characters,
        &json!({ "name": "Ada", "instructions": "Plan first.", "skills": [{ "source": "personal", "key": "my-pdf", "enabled": true }] }),
    );
    let bo = character(
        &characters,
        &json!({ "name": "Bo", "skills": [
        { "source": team, "key": "pdf", "enabled": true },
        { "source": other, "key": "pdf", "enabled": false },
    ] }),
    );
    let (one, two) = (probe_session(&chat), probe_session(&chat));
    choose(&characters, Scope::Session, Some(&one), Some(&ada));
    choose(&characters, Scope::Session, Some(&two), Some(&bo));
    chat.send(&one, "hello").expect("it is sent");
    chat.send(&two, "hello").expect("it is sent");
    let told_ada = &received(&one)[0].1;
    assert!(
        told_ada.starts_with("From here on you act as Ada.\n\nPlan first.\n\n"),
        "{told_ada}"
    );
    assert!(
        told_ada.contains(&format!(
            "- my-pdf (your own): Fill forms my way. — {}",
            own_file.display()
        )),
        "{told_ada}"
    );
    assert_eq!(told_ada.matches("Plan first.").count(), 1, "{told_ada}");
    let told_bo = &received(&two)[0].1;
    assert_eq!(told_bo.matches("- pdf (").count(), 1, "{told_bo}");
    assert!(
        told_bo.contains(&format!(
            "- pdf (Team): Fill PDF forms. — {}",
            library_file.display()
        )),
        "{told_bo}"
    );
}

#[test]
fn a_library_that_holds_the_persons_own_skills_is_refused() {
    let computer = Computer::new("skills-own");
    computer.install_all();
    let (_chat, _councils, _characters, skills) = skills_on(&computer);
    let listing = skills.list().expect("the skills are listed");
    let own = std::path::PathBuf::from(
        listing["sources"][0]["path"]
            .as_str()
            .expect("the person's own come first"),
    );
    std::fs::create_dir_all(&own).expect("the folder is made");
    for path in [own.as_path(), own.parent().expect("it has a parent")] {
        assert!(
            skills
                .add_library(&json!({ "name": "Mine", "path": path.to_string_lossy() }))
                .is_err(),
            "{} would list the same skills twice",
            path.display()
        );
    }
}

#[test]
fn a_character_given_an_agent_or_a_skill_there_is_none_of_is_refused_with_those_there_are() {
    let computer = Computer::new("characters-unknown");
    computer.install_all();
    let (_chat, _councils, characters, skills) = skills_on(&computer);
    skills
        .create(&json!({ "key": "review", "description": "Review a diff.", "instructions": "" }))
        .expect("the skill is made");
    let refused = |change: &Value| match characters.create(change) {
        Err(CharacterError::Invalid(why)) => why,
        other => panic!("{change} was not refused: {other:?}"),
    };
    let agent = refused(&json!({
        "name": "Ada",
        "preferredSeats": [{ "host": "probe-hots", "connection": null, "model": null, "effort": null }],
    }));
    assert!(
        agent.contains("probe-hots") && agent.contains(PROBE_TWO),
        "{agent}"
    );
    let skill = refused(&json!({
        "name": "Ada",
        "skills": [{ "source": "personal", "key": "reveiw", "enabled": true }],
    }));
    assert!(skill.contains("personal/review"), "{skill}");
    let copied = skills
        .customize(&json!({ "source": "personal", "key": "reveiw", "as": "mine" }))
        .expect_err("there is no such skill");
    assert!(
        matches!(&copied, SkillError::Invalid(why) if why.contains("personal/review")),
        "{copied:?}"
    );
    assert_eq!(characters.book().unwrap().characters.len(), 0);
}

#[test]
fn a_missing_library_keeps_the_characters_skill_unoffered_until_its_folder_is_added_again() {
    let computer = Computer::new("skills-missing");
    computer.install_all();
    let (chat, _councils, characters, skills) = skills_on(&computer);
    let folder = computer.root.join("libraries/gone");
    skill_package(&folder.join("lint"), "lint", "Lint the code.");
    let gone = added_library(&skills, "Gone", &folder);
    let ada = character(
        &characters,
        &json!({ "name": "Ada", "skills": [{ "source": gone, "key": "lint", "enabled": true }] }),
    );
    std::fs::remove_dir_all(&folder).expect("the library's folder goes");

    let listing = skills.list().expect("it still lists");
    let source = listing["sources"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["id"] == gone.as_str())
        .unwrap()
        .clone();
    assert_eq!(source["state"], "missing");
    assert!(listing["skills"]
        .as_array()
        .unwrap()
        .iter()
        .all(|s| s["source"] != gone.as_str()));
    // The character keeps the skill it had; its agent is not offered what cannot be read.
    assert_eq!(
        characters.book().unwrap().find(&ada).unwrap().skills.len(),
        1
    );
    let session = probe_session(&chat);
    choose(&characters, Scope::Session, Some(&session), Some(&ada));
    chat.send(&session, "hello").expect("it is sent");
    assert_eq!(
        received(&session),
        [("send", format!("{}\n\nhello", brief_of("Ada")))]
    );
    characters
        .change(
            &ada,
            &json!({ "skills": [{ "source": gone, "key": "lint", "enabled": false }] }),
        )
        .expect("a kept skill can be switched off");

    // Forgotten, then the same folder added again: the same source, offered again.
    skills.remove_library(&gone).expect("it is forgotten");
    assert!(matches!(
        skills.remove_library(&gone),
        Err(SkillError::Unknown(_))
    ));
    skill_package(&folder.join("lint"), "lint", "Lint the code.");
    assert_eq!(added_library(&skills, "Back", &folder), gone);
    characters
        .change(
            &ada,
            &json!({ "skills": [{ "source": gone, "key": "lint", "enabled": true }] }),
        )
        .expect("it is switched on again");
    let again = probe_session(&chat);
    choose(&characters, Scope::Session, Some(&again), Some(&ada));
    chat.send(&again, "hello").expect("it is sent");
    assert!(
        received(&again)[0]
            .1
            .contains("- lint (Back): Lint the code."),
        "{:?}",
        received(&again)
    );
}

#[test]
fn duplicate_names_and_skills_no_source_offers_are_refused_in_words() {
    let computer = Computer::new("skills-duplicates");
    computer.install_all();
    let (_chat, _councils, characters, skills) = skills_on(&computer);
    let folder = computer.root.join("libraries/twice");
    skill_package(&folder.join("a"), "same", "One.");
    skill_package(&folder.join("b"), "same", "Two.");
    skill_package(&folder.join("c"), "fine", "Fine.");
    let twice = added_library(&skills, "Twice", &folder);
    // Two packages of one library under one name: neither is offered, and both are named.
    let listing = skills.list().expect("it lists");
    let keys: Vec<&str> = listing["skills"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|s| s["source"] == twice.as_str())
        .map(|s| s["key"].as_str().unwrap())
        .collect();
    assert_eq!(keys, ["fine"]);
    let problems: Vec<&str> = listing["problems"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["problem"].as_str().unwrap())
        .collect();
    assert_eq!(problems.len(), 2, "{problems:?}");
    assert!(
        problems
            .iter()
            .all(|p| p.contains("more than one package here is called same")),
        "{problems:?}"
    );
    assert!(matches!(
        characters.create(&json!({ "name": "Ada", "skills": [{ "source": twice, "key": "same", "enabled": true }] })),
        Err(CharacterError::Invalid(_))
    ));
    // A library's name and folder, and a key of the person's own, are each taken once.
    for taken in [
        json!({ "name": "twice", "path": computer.root.to_string_lossy() }),
        json!({ "name": "Again", "path": folder.to_string_lossy() }),
        json!({ "name": "Nowhere", "path": computer.root.join("nowhere").to_string_lossy() }),
        json!({ "name": "Relative", "path": "libraries/twice" }),
    ] {
        assert!(
            matches!(skills.add_library(&taken), Err(SkillError::Invalid(_))),
            "{taken} was added"
        );
    }
    let draft =
        json!({ "key": "review", "description": "Review a diff.", "instructions": "Read it all." });
    skills.create(&draft).expect("it is made");
    let again = skills.create(&draft).expect_err("the key is taken");
    assert!(
        matches!(&again, SkillError::Invalid(why) if why.contains("already have a skill called review")),
        "{again:?}"
    );
    let copy = skills
        .customize(&json!({ "source": "personal", "key": "review", "as": "review" }))
        .expect_err("the key is taken");
    assert!(
        matches!(&copy, SkillError::Invalid(why) if why.contains("already have a skill called review")),
        "{copy:?}"
    );
    for bad in [
        json!({ "key": "Two Words", "description": "d", "instructions": "" }),
        json!({ "key": "ok", "description": "two\nlines", "instructions": "" }),
        json!({ "key": "ok", "description": " ", "instructions": "" }),
    ] {
        assert!(
            matches!(skills.create(&bad), Err(SkillError::Invalid(_))),
            "{bad} was made"
        );
    }
}

#[test]
fn a_character_kept_before_it_had_one_text_opens_with_all_of_it_and_is_saved_in_one_text() {
    let computer = Computer::new("characters-older");
    computer.install_all();
    let (_chat, _councils, characters) = characters_on(&computer);
    let app = computer.root.join("app");
    let older = json!({
        "id": "older", "createdAt": "2026-12-01T00:00:00.000Z", "name": "Old",
        "description": "A careful architect.", "instructions": "Name the trade-offs.",
        "specialties": ["storage"], "style": "terse", "avatar": "O", "preferredSeats": [],
        "example": null, "retired": false,
    });
    nightshift_application::system::app_store::AppStore::open(&app)
        .expect("the store opens")
        .put(
            nightshift_application::system::app_store::Records::Characters,
            "older",
            &older.to_string(),
        )
        .expect("it is kept");
    let read = characters.book().expect("it reads");
    let old = read.find("older").expect("it is there");
    assert_eq!(
        old.instructions,
        "A careful architect.\n\nName the trade-offs.\n\nSpecialties: storage.\n\nStyle: terse."
    );
    characters
        .change("older", &json!({ "avatar": "OL" }))
        .expect("it is saved");
    let kept: Value = nightshift_application::system::app_store::AppStore::open(&app)
        .unwrap()
        .all(nightshift_application::system::app_store::Records::Characters)
        .unwrap()
        .into_iter()
        .find(|(id, _)| id == "older")
        .map(|(_, record)| serde_json::from_str(&record).unwrap())
        .unwrap();
    assert_eq!(kept["instructions"], old.instructions.as_str());
    assert_eq!(kept["avatar"], "OL");
    assert!(
        ["description", "style", "specialties"]
            .iter()
            .all(|f| kept.get(f).is_none()),
        "{kept}"
    );
}

#[test]
fn one_character_on_two_hosts_shows_both_in_its_work_with_each_host() {
    let computer = Computer::new("characters-hosts");
    computer.install_all();
    let (chat, _councils, characters) = characters_on(&computer);
    let ada = character(&characters, &json!({ "name": "Ada" }));
    choose(&characters, Scope::Person, None, Some(&ada));
    let on_probe = probe_session(&chat);
    let on_two = chat
        .start(
            &Seat::parse("probe-two model gamma").expect("a seat"),
            Purpose::Assistant,
            None,
        )
        .expect("a session")
        .id;
    chat.send(&on_probe, "one").expect("it is sent");
    std::thread::sleep(Duration::from_millis(5));
    chat.send(&on_two, "two").expect("it is sent");
    let work: Vec<Value> = characters
        .work(&ada)
        .expect("its work reads")
        .iter()
        .map(nightshift_domain::character::Work::to_json)
        .collect();
    assert_eq!(work.len(), 2, "{work:?}");
    assert_eq!(
        (&work[0]["id"], &work[0]["host"], &work[0]["model"]),
        (&json!(on_two), &json!(PROBE_TWO), &json!("gamma"))
    );
    assert_eq!(
        (&work[1]["id"], &work[1]["host"], &work[1]["model"]),
        (&json!(on_probe), &json!(PROBE), &Value::Null)
    );
    assert!(work
        .iter()
        .all(|w| w["nameThen"] == "Ada" && w["kind"] == "session"));
    assert!(matches!(
        characters.work("nobody"),
        Err(CharacterError::Unknown(_))
    ));
}

#[test]
fn the_narrowest_choice_applies_and_clearing_it_restores_the_wider_one() {
    let computer = Computer::new("characters-scopes");
    computer.install_all();
    let project = project_with_a_run(&computer);
    let (chat, _councils, characters) = characters_on(&computer);
    let mine = character(&characters, &json!({ "name": "Mine" }));
    let theirs = character(&characters, &json!({ "name": "Project" }));
    let own = character(&characters, &json!({ "name": "Own" }));
    let seat = Seat::parse("probe-host").expect("a seat");
    let elsewhere = probe_session(&chat);
    let planning = |chat: &Chat| {
        chat.start(&seat, Purpose::Plan, Some(project.clone()))
            .expect("a plan session")
            .id
    };
    let (first, second) = (planning(&chat), planning(&chat));
    let applied = |id: &str| acting_of(&chat, id);
    let is = |c: &str, from: &str| json!({ "character": c, "from": from });

    choose(&characters, Scope::Person, None, Some(&mine));
    for id in [&elsewhere, &first, &second] {
        assert_eq!(
            applied(id),
            is(&mine, "person"),
            "the default applies everywhere"
        );
    }
    choose(&characters, Scope::Project, Some(&project), Some(&theirs));
    assert_eq!(
        applied(&elsewhere),
        is(&mine, "person"),
        "another project keeps the default"
    );
    assert_eq!(applied(&first), is(&theirs, "project"));
    choose(&characters, Scope::Session, Some(&second), Some(&own));
    assert_eq!(
        applied(&second),
        is(&own, "session"),
        "the session's own choice wins"
    );
    assert_eq!(applied(&first), is(&theirs, "project"));
    chat.send(&first, "go").expect("it is sent");
    assert_eq!(
        received(&first)[0].1,
        format!("{}\n\ngo", brief_of("Project"))
    );

    choose(&characters, Scope::Session, Some(&second), None);
    assert_eq!(
        applied(&second),
        is(&theirs, "project"),
        "clearing restores the project's"
    );
    choose(&characters, Scope::Project, Some(&project), None);
    assert_eq!(
        applied(&first),
        is(&mine, "person"),
        "and then the person's"
    );
    choose(&characters, Scope::Person, None, None);
    assert_eq!(applied(&first), json!({ "character": null, "from": null }));
    let listed = characters.list().expect("it lists");
    assert_eq!(listed["personDefault"], Value::Null);
    assert_eq!(listed["projects"], json!({}));
    assert_eq!(listed["characters"].as_array().map(Vec::len), Some(3));
    assert!(matches!(
        characters.choose(&Choice {
            scope: Scope::Project,
            target: Some("no-such-project".into()),
            council: None,
            character: Some(mine.clone()),
        }),
        Err(CharacterError::Invalid(why)) if why.contains(&project)
    ));
    assert!(matches!(
        characters.choose(&Choice {
            scope: Scope::Person,
            target: None,
            council: None,
            character: Some("no-such-character".into()),
        }),
        Err(CharacterError::Invalid(_))
    ));
}

#[test]
fn a_rename_is_recorded_from_the_next_message_and_earlier_work_keeps_the_old_name() {
    let computer = Computer::new("characters-rename");
    computer.install_all();
    let (chat, _councils, characters) = characters_on(&computer);
    let ada = character(&characters, &json!({ "name": "Ada" }));
    let id = probe_session(&chat);
    choose(&characters, Scope::Session, Some(&id), Some(&ada));
    exchange(&chat, &id, "one", "fine", None);
    std::thread::sleep(Duration::from_millis(5));
    let renamed = characters
        .change(&ada, &json!({ "name": "Ada Lovelace" }))
        .expect("it is renamed");
    assert_eq!(
        (renamed.id.as_str(), renamed.name.as_str()),
        (ada.as_str(), "Ada Lovelace")
    );
    chat.send(&id, "two").expect("it is sent");
    assert_eq!(
        character_events(&chat, &id),
        [
            (Some("Ada".to_owned()), PROBE.to_owned()),
            (Some("Ada Lovelace".to_owned()), PROBE.to_owned()),
        ]
    );
    assert_eq!(
        received(&id)[1].1,
        format!("{}\n\ntwo", brief_of("Ada Lovelace"))
    );
    let names: Vec<String> = characters
        .work(&ada)
        .expect("its work reads")
        .into_iter()
        .map(|w| w.name_then)
        .collect();
    assert_eq!(names, ["Ada Lovelace", "Ada"]);
    assert!(matches!(
        characters.change(&ada, &json!({ "name": "  " })),
        Err(CharacterError::Invalid(_))
    ));
    assert!(matches!(
        characters.create(&json!({ "example": "emperor" })),
        Err(CharacterError::Invalid(_))
    ));
}

#[test]
fn a_council_participant_takes_its_character_and_can_be_given_another() {
    use nightshift_application::app::council::Renaming;
    let computer = Computer::new("characters-council");
    computer.install_all();
    let project = project_with_a_run(&computer);
    let (chat, councils, characters) = characters_on(&computer);
    let ada = character(&characters, &json!({ "name": "Ada" }));
    let bo = character(&characters, &json!({ "name": "Bo" }));
    let id = councils
        .start(
            &project,
            "night",
            &[
                Joining {
                    character: Some(ada.clone()),
                    ..seated("probe-host", None)
                },
                seated("probe-two", Some("Plain")),
            ],
            None,
        )
        .expect("the council starts");
    let all = members(&councils, &id);
    assert_eq!(
        all[0].1, "Ada",
        "a participant with a character is named after it"
    );
    let detail = councils.detail(&id).expect("it reads");
    let participant = detail["participants"][0]["id"]
        .as_str()
        .expect("an id")
        .to_owned();
    assert_eq!(
        detail["participants"][0]["character"],
        json!({ "character": ada, "from": "participant" })
    );
    assert_eq!(
        detail["participants"][1]["character"],
        json!({ "character": null, "from": null })
    );
    let done = answering(all.clone(), 10, |l, _| format!("{l} answers"));
    councils.say(&id, &owner("@Ada what now?")).expect("asked");
    settled(&councils, &id);
    assert!(received(&all[0].0)[0].1.starts_with(&brief_of("Ada")));
    councils
        .rename(
            &id,
            &participant,
            &Renaming {
                character: Some(Some(bo.clone())),
                ..Renaming::default()
            },
        )
        .expect("it is given another");
    councils.say(&id, &owner("@Ada and now?")).expect("asked");
    settled(&councils, &id);
    done.store(true, std::sync::atomic::Ordering::SeqCst);
    let got = received(&all[0].0);
    assert!(got[1].1.starts_with(&brief_of("Bo")), "{}", got[1].1);
    assert_eq!(
        councils.detail(&id).expect("it reads")["participants"][0]["character"],
        json!({ "character": bo, "from": "participant" })
    );
    let kinds = |c: &str| -> Vec<String> {
        characters
            .work(c)
            .expect("its work reads")
            .iter()
            .map(|w| w.to_json()["kind"].as_str().unwrap_or_default().to_owned())
            .collect()
    };
    assert_eq!(kinds(&bo), ["session", "participant"]);
    assert_eq!(
        kinds(&ada),
        ["session"],
        "what Ada did stays, the binding moved"
    );
    // The other participant was never given one, and nothing applies to it.
    assert_eq!(character_events(&chat, &all[1].0), []);
}

#[test]
fn a_restart_keeps_the_binding_and_records_nothing_new_until_it_changes() {
    let computer = Computer::new("characters-restart");
    computer.install_all();
    let (chat, councils, characters) = characters_on(&computer);
    let ada = character(&characters, &json!({ "name": "Ada" }));
    let bo = character(&characters, &json!({ "name": "Bo" }));
    let id = probe_session(&chat);
    choose(&characters, Scope::Session, Some(&id), Some(&ada));
    exchange(&chat, &id, "one", "fine", None);
    (hooks_of(&id)[0].host_session)("host-conversation-1".into());
    drop((characters, councils, chat));

    let (again, _councils, characters) = characters_on(&computer);
    again.load().expect("the sessions load");
    characters.load().expect("the characters load");
    assert_eq!(
        acting_of(&again, &id),
        json!({ "character": ada, "from": "session" })
    );
    again.send(&id, "two").expect("it is sent");
    assert_eq!(character_events(&again, &id).len(), 1, "nothing changed");
    assert_eq!(
        received(&id)[1],
        ("send", "two".to_owned()),
        "the resumed agent already knows who it is"
    );
    turn_ends(hooks_of(&id).last().expect("its agent"));
    choose(&characters, Scope::Session, Some(&id), Some(&bo));
    again.send(&id, "three").expect("it is sent");
    assert_eq!(
        character_events(&again, &id),
        [
            (Some("Ada".to_owned()), PROBE.to_owned()),
            (Some("Bo".to_owned()), PROBE.to_owned()),
        ]
    );
}

#[test]
fn a_character_another_program_changes_is_seen_by_the_app_once() {
    let computer = Computer::new("characters-elsewhere");
    computer.install_all();
    let (chat, _councils, characters, skills) = skills_on(&computer);
    let ada = character(&characters, &json!({ "name": "Ada" }));
    let id = probe_session(&chat);
    choose(&characters, Scope::Session, Some(&id), Some(&ada));
    characters.look_again().expect("the app's own changes");
    let store =
        nightshift_application::system::app_store::AppStore::open(&computer.root.join("app"))
            .expect("the store opens beside the app");
    change_in(&store, &skills, &ada, &json!({ "retired": true })).expect("it is changed");
    assert_eq!(acting_of(&chat, &id)["character"], ada.as_str());
    assert_eq!(characters.look_again(), Ok(true));
    assert_eq!(acting_of(&chat, &id)["character"], Value::Null);
    assert_eq!(characters.look_again(), Ok(false));
}

#[test]
fn a_retired_character_takes_no_new_work_and_keeps_what_it_did() {
    let computer = Computer::new("characters-retire");
    computer.install_all();
    let (chat, _councils, characters) = characters_on(&computer);
    let ada = character(&characters, &json!({ "name": "Ada" }));
    let id = probe_session(&chat);
    choose(&characters, Scope::Session, Some(&id), Some(&ada));
    exchange(&chat, &id, "one", "fine", None);
    let retired = characters
        .change(&ada, &json!({ "retired": true }))
        .expect("it is retired");
    assert!(retired.retired);
    assert_eq!(
        acting_of(&chat, &id),
        json!({ "character": null, "from": null })
    );
    chat.send(&id, "two").expect("it is sent");
    assert_eq!(
        character_events(&chat, &id),
        [
            (Some("Ada".to_owned()), PROBE.to_owned()),
            (None, PROBE.to_owned()),
        ]
    );
    assert_eq!(received(&id)[1].1, format!("{NO_CHARACTER}\n\ntwo"));
    assert!(chat
        .transcript(&id)
        .expect("it reads")
        .contains("- acting as no character · "));
    let work = characters.work(&ada).expect("its work reads");
    assert_eq!(work.len(), 1);
    assert_eq!(work[0].name_then, "Ada");
    let listed = characters.list().expect("it lists");
    assert_eq!(
        listed["characters"][0]["retired"], true,
        "it is kept, not deleted"
    );
    let other = probe_session(&chat);
    assert!(matches!(
        chat.choose_character(&other, Some(ada.clone())),
        Err(ChatError::Invalid(_))
    ));
}

#[test]
fn a_rewound_conversation_keeps_the_character_chosen_for_it() {
    let computer = Computer::new("characters-rewind");
    computer.install_all();
    let (chat, _councils, characters) = characters_on(&computer);
    let ada = character(&characters, &json!({ "name": "Ada" }));
    let id = probe_session(&chat);
    choose(&characters, Scope::Session, Some(&id), Some(&ada));
    exchange(&chat, &id, "one", "fine", None);
    exchange(&chat, &id, "two", "fine", None);
    let second = said(&chat, &id)
        .into_iter()
        .find(|(_, _, text)| text == "two")
        .expect("the second message")
        .0;
    let (new, _) = chat.rewind(&id, second, "two, better").expect("it rewinds");
    assert_eq!(acting_of(&chat, &new.id)["character"], ada.as_str());
    assert!(!received(&new.id)[0].1.contains(NO_CHARACTER));
}

#[test]
fn a_character_changes_no_seat_launch_or_tool_of_its_session() {
    use nightshift_application::app::mcp::Door as _;
    let computer = Computer::new("characters-rights");
    computer.install_all();
    let (chat, _councils, characters) = characters_on(&computer);
    let ada = character(
        &characters,
        &json!({ "name": "Ada", "preferredSeats": [{ "host": PROBE_TWO, "connection": null, "model": "gamma", "effort": null }] }),
    );
    let seat = Seat::parse("probe-host model beta effort high").expect("a seat");
    let start = || {
        chat.start(&seat, Purpose::Assistant, None)
            .expect("a session")
    };
    let (plain, acting) = (start(), start());
    choose(&characters, Scope::Session, Some(&acting.id), Some(&ada));
    chat.send(&plain.id, "hello").expect("it is sent");
    chat.send(&acting.id, "hello").expect("it is sent");
    let launched = |id: &str| {
        let mut l = launches_of(id).pop().expect("a launch");
        // What differs between any two sessions: their own address, key, name in the environment,
        // attachments folder and instructions file.
        l.mcp_url.clear();
        l.token.clear();
        l.env.retain(|(name, _)| name != "NIGHTSHIFT_CHAT");
        l.read_dirs.clear();
        l.instructions_file.clear();
        format!("{l:?}")
    };
    assert_eq!(launched(&plain.id), launched(&acting.id));
    assert_eq!(launches_of(&acting.id).len(), 1);
    let seated = |id: &str| {
        let s = chat.session(id).expect("the session");
        (s.host, s.connection, s.model, s.effort)
    };
    assert_eq!(
        seated(&plain.id),
        seated(&acting.id),
        "its preferred seat is not applied"
    );
    let (plain_door, acting_door) = (chat.door(&plain.id), chat.door(&acting.id));
    assert_eq!(plain_door.tools(), acting_door.tools());
    assert_eq!(plain_door.own_tools(), acting_door.own_tools());
}

use nightshift_application::app::delegations::Delegations;
use nightshift_application::app::mcp::Door as _;

/// One open screen: it listens, and keeps every event it hears.
struct OneScreen(Mutex<Vec<Value>>);

impl Sink for OneScreen {
    fn publish(&self, event: &Value) {
        self.0.lock().unwrap().push(event.clone());
    }
    fn listeners(&self) -> usize {
        1
    }
}

/// The open screen's answer to the first catalog call it hears: the action ran.
fn screen_runs_the_call(screen: &OneScreen, bridge: &Bridge) -> Value {
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    loop {
        let heard = screen
            .0
            .lock()
            .unwrap()
            .iter()
            .find(|e| e["type"] == json!("catalog-call"))
            .cloned();
        if let Some(event) = heard {
            let receipt = json!({ "key": event["call"]["key"], "idempotencyKey": event["call"]["idempotencyKey"], "status": "executed",
                "state": { "revision": 2, "path": "/", "theme": null, "language": null, "dock": null } });
            bridge
                .resolve(event["callId"].as_str().expect("a call id"), receipt, None)
                .expect("the receipt is taken and kept");
            return event;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "no call reached the screen"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn a_representatives_call_keeps_who_asked_who_acted_under_which_delegation_and_which_agent_ran_it()
{
    let computer = Computer::new("delegated-receipt");
    let screen = Arc::new(OneScreen(Mutex::new(Vec::new())));
    let sink: Arc<dyn Sink> = screen.clone();
    let bridge = Arc::new(Bridge::new(Arc::clone(&sink)));
    let (spawner, _) = recording_spawner();
    let app = computer.root.join("app");
    let chat = Chat::new(
        sink,
        Arc::clone(&bridge),
        spawner,
        app.clone(),
        "http://127.0.0.1:1".into(),
    );
    let councils = Councils::new(
        &chat,
        Arc::new(NoScreens),
        app.clone(),
        MemoryPlans::new(COUNCIL_PLAN),
    );
    let characters = Characters::new(&chat, &councils, &Skills::new(app.clone()), app.clone());
    characters.load().expect("the characters load");
    let delegations = Delegations::new(&chat, app);
    let ada = character(&characters, &json!({ "name": "Ada" }));
    let session = probe_session(&chat);
    choose(&characters, Scope::Session, Some(&session), Some(&ada));
    bridge.report(
        "screen-1",
        vec![json!({ "key": "runs.stop", "kind": "write", "description": "Stop a run.",
            "arguments": { "type": "object", "properties": {}, "required": [], "additionalProperties": false } })],
    );
    let granted = delegations
        .grant(&json!({ "representative": ada, "actions": ["runs.stop"], "level": "execute" }))
        .expect("the person grants it");

    let answering = {
        let (screen, bridge) = (Arc::clone(&screen), Arc::clone(&bridge));
        std::thread::spawn(move || screen_runs_the_call(&screen, &bridge))
    };
    let receipt = chat
        .door(&session)
        .call(json!({ "key": "runs.stop", "args": {}, "idempotencyKey": "stop-1" }))
        .expect("the screen answers");
    let event = answering.join().expect("the screen answered");

    let model = chat.session(&session).expect("the session").model;
    let behind = json!({
        "requester": "owner", "representative": ada, "delegation": granted.id,
        "agent": { "sessionId": session, "host": "probe-host", "model": model },
    });
    assert_eq!(event["onBehalf"], behind);
    assert_eq!(event["authority"]["authority"], json!("run"));
    assert_eq!(receipt["onBehalf"], behind);
    let kept = delegations.receipts().expect("the receipts read");
    assert_eq!(kept.len(), 1, "{kept:?}");
    assert_eq!(kept[0]["receipt"]["onBehalf"], behind);
    assert_eq!(kept[0]["receipt"]["status"], json!("executed"));
    assert_eq!(kept[0]["authority"]["delegation"], json!(granted.id));
}

use nightshift_application::app::board::{BoardError, Boards, Parts, Starts};
use nightshift_application::app::shift_actions::{Start, Target};

/// A start that records each plan it is asked to start, and answers a shift of its own.
#[derive(Default)]
struct Starting {
    started: Mutex<Vec<Start>>,
}

impl Starts for Starting {
    fn start(&self, _: &Path, request: &Start, _: bool) -> Result<String, String> {
        let mut all = self.started.lock().unwrap();
        all.push(request.clone());
        Ok(format!("run-{}", all.len()))
    }
}

impl Starting {
    fn count(&self) -> usize {
        self.started.lock().unwrap().len()
    }
}

struct BoardApp {
    councils: Arc<Councils>,
    delegations: Arc<Delegations>,
    boards: Arc<Boards>,
    starting: Arc<Starting>,
    project: String,
}

/// A board's app over `computer`: its plan in `plans`, its council and delegations beside it.
fn boards_on(computer: &Computer, plans: &Arc<impl PlanFiles + 'static>) -> BoardApp {
    let project = project_with_a_run(computer);
    let (chat, councils) = councils_on(computer, Arc::clone(plans));
    let delegations = Delegations::new(&chat, computer.root.join("app"));
    drop(chat);
    let starting = Arc::new(Starting::default());
    let boards = Boards::new(
        Parts {
            councils: Arc::clone(&councils),
            delegations: Arc::clone(&delegations),
            plans: Arc::clone(plans) as Arc<dyn nightshift_application::app::council::PlanFiles>,
            starts: Arc::clone(&starting) as Arc<dyn Starts>,
            sink: Arc::new(NoScreens),
        },
        computer.root.join("app"),
    );
    BoardApp {
        councils,
        delegations,
        boards,
        starting,
        project,
    }
}

impl BoardApp {
    fn detail(&self) -> Value {
        self.boards
            .detail(&self.project, "night")
            .expect("the board reads")
    }

    /// One change made by the person's own click, from the board as it stands now.
    fn change(&self, mut change: Value) -> Result<Value, BoardError> {
        change["boardRevision"] = self.detail()["revision"].clone();
        self.boards.change(&self.project, "night", &change, true)
    }

    fn made(&self, change: Value) -> Value {
        self.change(change).expect("the change is made")
    }

    fn plan_revision(&self) -> String {
        self.detail()["planRevision"].as_str().unwrap().to_owned()
    }

    /// The board once no route waits for an answer.
    fn settled(&self) -> Value {
        for _ in 0..2000 {
            let d = self.detail();
            let waiting = d["proposals"]
                .as_array()
                .unwrap()
                .iter()
                .flat_map(|p| p["routes"].as_array().unwrap())
                .any(|r| !r["waiting"].as_array().unwrap().is_empty());
            if !waiting {
                return d;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("a route never ended")
    }
}

fn proposal<'a>(detail: &'a Value, title: &str) -> &'a Value {
    detail["proposals"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["title"] == title)
        .unwrap_or_else(|| panic!("no proposal {title}: {detail}"))
}

fn idea(title: &str, text: &str) -> Value {
    json!({ "op": "add", "title": title, "text": text, "scope": "idea" })
}

#[test]
fn a_board_worked_alone_with_every_stage_off_accepts_approves_and_dispatches_once() {
    let computer = Computer::new("board-solo");
    let plans = MemoryPlans::new(COUNCIL_PLAN);
    let app = boards_on(&computer, &plans);
    let fresh = app.detail();
    assert_eq!(fresh["revision"], 0);
    assert_eq!(
        fresh["workflow"],
        json!(["propose", "review", "revise", "approve", "dispatch"])
    );
    assert_eq!(fresh["councilId"], Value::Null);

    let none = app.made(json!({ "op": "workflow", "stages": [] }));
    assert_eq!(none["workflow"], json!([]));
    let added = app.made(idea("Write the guide", "Verify: the guide reads."));
    let id = proposal(&added, "Write the guide")["id"].clone();
    let base = app.plan_revision();
    let accepted = app.made(json!({ "op": "accept", "id": id, "planRevision": base }));
    let written = plans.text.lock().unwrap().clone();
    let ids = nightshift_domain::punch::item_ids(&written);
    let p = proposal(&accepted, "Write the guide");
    assert_eq!(p["state"], "accepted");
    assert_eq!(ids.len(), 2, "{written}");
    assert_eq!(ids[0], "aa11", "the item there keeps its id");
    assert_eq!(p["itemId"], json!(ids[1]));
    assert_eq!(p["saved"], json!({ "holds": true, "missing": [] }));
    assert_eq!(accepted["planRevision"], p["acceptedRevision"]);
    // Accepting it again writes nothing twice.
    let again =
        app.change(json!({ "op": "accept", "id": id, "planRevision": app.plan_revision() }));
    assert!(matches!(again, Err(BoardError::Invalid(_))), "{again:?}");
    assert_eq!(*plans.text.lock().unwrap(), written);

    let approved = app.made(json!({ "op": "approve", "planRevision": app.plan_revision() }));
    assert_eq!(approved["approved"]["revision"], accepted["planRevision"]);
    assert_eq!(app.starting.count(), 0, "approval alone launches nothing");
    let before = approved["revision"].as_u64().unwrap();
    let dispatch = json!({ "op": "dispatch", "planRevision": app.plan_revision(), "host": "probe-host", "model": "alpha" });
    let sent = app.made(dispatch.clone());
    assert_eq!(sent["dispatched"]["shift"], "run-1");
    assert_eq!(
        sent["dispatched"]["revision"],
        approved["approved"]["revision"]
    );
    let started = app.starting.started.lock().unwrap().clone();
    assert_eq!(
        (
            started[0].target.clone(),
            started[0].host.as_str(),
            started[0].model.as_deref(),
            started[0].background
        ),
        (
            Target::Plan("night".into()),
            "probe-host",
            Some("alpha"),
            true
        )
    );
    // Retried, from the board as it stands or from the revision the first click saw, it answers
    // the same shift.
    app.made(dispatch.clone());
    let mut stale = dispatch;
    stale["boardRevision"] = json!(before);
    let retried = app
        .boards
        .change(&app.project, "night", &stale, true)
        .expect("the retry answers the run");
    assert_eq!(retried["dispatched"]["shift"], "run-1");
    assert_eq!(app.starting.count(), 1, "the plan is started once");
}

/// A council of Ana and Bo on the board's plan, with nobody reading an edit back.
fn ana_and_bo(app: &BoardApp) -> String {
    app.councils
        .start(
            &app.project,
            "night",
            &[
                seated("probe-host", Some("Ana")),
                seated("probe-two", Some("Bo")),
            ],
            Some(&json!({ "verifying": { "mode": "off", "count": 0, "verifiers": [] } })),
        )
        .expect("the council starts")
}

#[test]
fn one_after_another_they_answer_in_the_order_they_are_named() {
    let computer = Computer::new("board-order");
    computer.install_all();
    let plans = MemoryPlans::new(COUNCIL_PLAN);
    let app = boards_on(&computer, &plans);
    let council = ana_and_bo(&app);
    let all = members(&app.councils, &council);
    let done = answering(all, 10, |label, _| format!("{label}: fine.\nHolds: yes"));
    let made = app.made(idea("Alpha", "Export the notes."));
    let id = proposal(&made, "Alpha")["id"].clone();
    app.made(json!({ "op": "route", "id": id, "stage": "review", "to": ["Bo", "Ana"], "mode": "ordered" }));
    let d = app.settled();
    done.store(true, std::sync::atomic::Ordering::SeqCst);
    let said: Vec<&str> = proposal(&d, "Alpha")["responses"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["text"].as_str().unwrap())
        .collect();
    assert_eq!(said, ["Bo: fine.\nHolds: yes", "Ana: fine.\nHolds: yes"]);
}

#[test]
fn two_proposals_go_out_at_once_and_one_comes_back_revised_with_its_dissent_kept() {
    let computer = Computer::new("board-routes");
    computer.install_all();
    let plans = MemoryPlans::new(COUNCIL_PLAN);
    let app = boards_on(&computer, &plans);
    let council = ana_and_bo(&app);
    let all = members(&app.councils, &council);
    let done = answering(all.clone(), 10, |label, prompt| {
        if label == "Ana" && prompt.contains("Proposal \"Alpha\"") && prompt.contains("revision 1")
        {
            "Alpha misses the export.\nHolds: no".to_owned()
        } else if label == "Bo" && prompt.contains("Everyone has answered") {
            let asked = prompt.contains(&nightshift_domain::board::ask_stance());
            format!(
                "Not after all.\n{}Position: changed",
                if asked { "Holds: no\n" } else { "" }
            )
        } else {
            format!("{label}: fine.\nHolds: yes")
        }
    });
    app.made(idea("Alpha", "Export the notes."));
    let two = app.made(idea("Beta", "Print the notes."));
    assert_eq!(two["councilId"], json!(council));
    let (alpha, beta) = (
        proposal(&two, "Alpha")["id"].clone(),
        proposal(&two, "Beta")["id"].clone(),
    );
    app.made(json!({ "op": "route", "id": alpha, "stage": "review", "to": ["Ana", "Bo"], "mode": "independent" }));
    let both = app.made(json!({ "op": "route", "id": beta, "stage": "challenge", "to": ["Ana", "Bo"], "mode": "together" }));
    // The second goes out while the first is still out; together, both are waited for to the end.
    assert_eq!(
        proposal(&both, "Beta")["routes"][0]["waiting"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    let d = app.settled();
    let a = proposal(&d, "Alpha");
    assert_eq!(a["responses"].as_array().unwrap().len(), 2);
    assert_eq!(a["disagreement"], true);
    let b = proposal(&d, "Beta");
    assert_eq!(
        b["responses"].as_array().unwrap().len(),
        4,
        "together: two first answers, then one exchange"
    );
    assert_eq!(
        b["disagreement"], true,
        "Bo let go of it in the exchange, Ana did not"
    );
    assert_eq!(b["stage"], "challenge");

    let revised =
        app.made(json!({ "op": "revise", "id": alpha, "text": "Export and print the notes." }));
    let a = proposal(&revised, "Alpha");
    assert_eq!(a["revisions"].as_array().unwrap().len(), 2);
    assert_eq!(
        a["disagreement"], false,
        "the new revision has no answers yet"
    );
    app.made(
        json!({ "op": "route", "id": alpha, "stage": "review", "to": ["Bo"], "mode": "ordered" }),
    );
    let d = app.settled();
    done.store(true, std::sync::atomic::Ordering::SeqCst);
    let a = proposal(&d, "Alpha");
    let said: Vec<(u64, Option<bool>)> = a["responses"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| (r["revision"].as_u64().unwrap(), r["agrees"].as_bool()))
        .collect();
    assert!(
        said.contains(&(1, Some(false))),
        "the dissent stays: {said:?}"
    );
    assert_eq!(said.last(), Some(&(2, Some(true))));
    assert_eq!(a["routes"][1]["to"].as_array().unwrap().len(), 1);
    // A participant asked about both at once answered one message at a time, each once.
    let asked: Vec<usize> = all.iter().map(|(s, _)| received(s).len()).collect();
    assert_eq!(asked, [3, 4]);
}

#[test]
fn custom_stages_and_owner_only_editing_and_the_saved_plan_is_compared_with_what_was_agreed() {
    use nightshift_application::app::chat::SessionTools as _;
    let computer = Computer::new("board-stages");
    computer.install_all();
    let plans = MemoryPlans::new(COUNCIL_PLAN);
    let app = boards_on(&computer, &plans);
    let council = app
        .councils
        .start(
            &app.project,
            "night",
            &[seated("probe-host", Some("Ana"))],
            Some(&json!({ "editing": { "mode": "owner", "editors": [] }, "verifying": { "mode": "off", "count": 0, "verifiers": [] } })),
        )
        .expect("the council starts");
    let all = members(&app.councils, &council);
    let edit = app
        .councils
        .call(&all[0].0, "council_plan_edit", &serde_json::Map::new());
    assert!(
        edit.is_some_and(|answer| answer.is_err()),
        "with owner-only editing no participant edits"
    );
    let done = answering(all.clone(), 10, |_, prompt| {
        if prompt.starts_with("Verify") || prompt.contains("Verify the saved plan") {
            "Put in: the careful line.\nHolds: yes".to_owned()
        } else {
            "It says too little.\nHolds: no".to_owned()
        }
    });
    let staged = app.made(json!({ "op": "workflow", "stages": ["challenge", "verify", "verify"] }));
    assert_eq!(staged["workflow"], json!(["challenge", "verify", "verify"]));
    let text =
        "Work with care.\n<<<<<<< find\n- Work.\n=======\n- Work with care.\n>>>>>>> replace\n";
    let added = app.made(json!({ "op": "add", "title": "Care", "text": text, "scope": "section", "target": "Shift contract" }));
    let id = proposal(&added, "Care")["id"].clone();
    let own = app.made(json!({ "op": "workflow", "id": id, "stages": ["review"] }));
    assert_eq!(proposal(&own, "Care")["workflow"], json!(["review"]));
    assert_eq!(own["workflow"], json!(["challenge", "verify", "verify"]));
    app.made(json!({ "op": "route", "id": id, "stage": "challenge", "to": ["Ana"], "mode": "independent" }));
    app.settled();
    // The owner accepts it over the dissent: it is the owner's own write.
    let accepted =
        app.made(json!({ "op": "accept", "id": id, "planRevision": app.plan_revision() }));
    assert!(plans.text.lock().unwrap().contains("- Work with care.\n"));
    assert_eq!(
        proposal(&accepted, "Care")["saved"],
        json!({ "holds": true, "missing": [] })
    );
    app.made(
        json!({ "op": "route", "id": id, "stage": "verify", "to": ["Ana"], "mode": "independent" }),
    );
    let d = app.settled();
    done.store(true, std::sync::atomic::Ordering::SeqCst);
    let verified = proposal(&d, "Care")["responses"]
        .as_array()
        .unwrap()
        .last()
        .unwrap()
        .clone();
    assert_eq!(
        (verified["stage"].as_str(), verified["agrees"].as_bool()),
        (Some("verify"), Some(true))
    );
    // Someone else's edit drops what was agreed: the board shows the saved plan no longer holds it.
    let edited = plans
        .text
        .lock()
        .unwrap()
        .replace("- Work with care.\n", "- Work.\n");
    *plans.text.lock().unwrap() = edited;
    assert_eq!(
        proposal(&app.detail(), "Care")["saved"],
        json!({ "holds": false, "missing": ["- Work with care."] })
    );
}

#[test]
fn a_stale_board_change_and_a_stale_plan_revision_are_refused_with_what_stands_now() {
    let computer = Computer::new("board-stale");
    let plans = MemoryPlans::new(COUNCIL_PLAN);
    let app = boards_on(&computer, &plans);
    let first = idea("One", "x");
    let mut seen = first.clone();
    seen["boardRevision"] = json!(0);
    app.boards
        .change(&app.project, "night", &seen, true)
        .expect("made");
    let Err(BoardError::Stale(now)) = app.boards.change(&app.project, "night", &seen, true) else {
        panic!("a change from revision 0 is stale")
    };
    assert_eq!(now["revision"], 1);
    assert_eq!(
        now["proposals"].as_array().unwrap().len(),
        1,
        "nothing was added twice"
    );

    let id = now["proposals"][0]["id"].clone();
    let old = app.plan_revision();
    let moved = plans
        .text
        .lock()
        .unwrap()
        .replace("- Work.", "- Work well.");
    *plans.text.lock().unwrap() = moved.clone();
    let Err(BoardError::PlanChanged { board, plan }) =
        app.change(json!({ "op": "accept", "id": id, "planRevision": old }))
    else {
        panic!("an accept from the older plan revision is refused")
    };
    assert_eq!(plan.text, moved);
    assert_eq!(board["proposals"][0]["state"], "open");
    assert_eq!(
        *plans.text.lock().unwrap(),
        moved,
        "the plan is not written"
    );
}

#[test]
fn the_sequence_flags_a_cycle_and_an_unmet_dependency_and_reordering_rewrites_nothing() {
    let computer = Computer::new("board-sequence");
    let plan = "# Punch List — night\n\n## Items\n\n- [ ] **1. Build.** <!-- id: aa11 -->\n  - After item 2.\n- [ ] **2. Fetch.** <!-- id: bb22 -->\n- [ ] **3. Ship.** <!-- id: cc33 -->\n  - After item 4.\n- [ ] **4. Sign.** <!-- id: dd44 -->\n  - After items 3 and 7.\n";
    let plans = MemoryPlans::new(plan);
    let app = boards_on(&computer, &plans);
    for t in ["A", "B", "C"] {
        app.made(idea(t, "x"));
    }
    let d = app.detail();
    let seq = &d["sequence"];
    assert_eq!(
        seq["order"],
        json!([
            { "itemId": "bb22", "number": 2, "title": "2. Fetch.", "after": [] },
            { "itemId": "aa11", "number": 1, "title": "1. Build.", "after": [2] },
            { "itemId": "cc33", "number": 3, "title": "3. Ship.", "after": [4] },
            { "itemId": "dd44", "number": 4, "title": "4. Sign.", "after": [3] },
        ])
    );
    assert_eq!(seq["cycles"], json!([[3, 4]]));
    // Build is written before Fetch, which it comes after; Ship before Sign; Sign names no item 7.
    assert_eq!(
        seq["unmet"],
        json!([
            { "item": 1, "waitsFor": 2, "later": true },
            { "item": 3, "waitsFor": 4, "later": true },
            { "item": 4, "waitsFor": 7, "later": false },
        ])
    );
    let c = proposal(&d, "C")["id"].clone();
    let moved = app.made(json!({ "op": "move", "id": c, "to": 0 }));
    let titles: Vec<&str> = moved["proposals"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["title"].as_str().unwrap())
        .collect();
    assert_eq!(titles, ["C", "A", "B"]);
    assert_eq!(moved["sequence"], d["sequence"]);
    assert_eq!(
        *plans.text.lock().unwrap(),
        plan,
        "the plan is never rewritten"
    );

    // Moving a plan item rewrites the plan from its revision: Fetch goes first, every line kept.
    let fetched = app.made(
        json!({ "op": "moveItem", "itemId": "bb22", "to": 0, "planRevision": app.plan_revision() }),
    );
    let now = plans.text.lock().unwrap().clone();
    assert_eq!(
        nightshift_domain::punch::item_ids(&now),
        ["bb22", "aa11", "cc33", "dd44"]
    );
    // The titles count the places, and what waits for an item follows it.
    for line in [
        "**1. Fetch.**",
        "**2. Build.**",
        "  - After item 1.",
        "  - After items 3 and 7.",
    ] {
        assert!(now.contains(line), "{line} in {now}");
    }
    assert_eq!(now.lines().count(), plan.lines().count(), "{now}");
    assert_eq!(
        fetched["sequence"]["unmet"],
        json!([
            { "item": 3, "waitsFor": 4, "later": true },
            { "item": 4, "waitsFor": 7, "later": false },
        ]),
        "Build no longer waits on an item written after it"
    );
    assert_eq!(
        fetched["planRevision"],
        json!(nightshift_application::planning::plan_record::revision(
            &now
        ))
    );
    // A move made from the plan revision before Fetch moved is refused with the plan as it stands.
    let before_move = nightshift_application::planning::plan_record::revision(plan);
    let Err(BoardError::PlanChanged { plan: current, .. }) = app.change(
        json!({ "op": "moveItem", "itemId": "dd44", "to": 2, "planRevision": before_move }),
    ) else {
        panic!("a move from an older plan revision is refused")
    };
    assert_eq!(current.text, now);
    assert_eq!(*plans.text.lock().unwrap(), now, "nothing was written");
}

#[test]
fn a_changed_plan_refuses_dispatch_a_review_only_delegation_starts_nothing_and_a_restart_keeps_it_all(
) {
    let computer = Computer::new("board-dispatch");
    let plans = MemoryPlans::new(COUNCIL_PLAN);
    let app = boards_on(&computer, &plans);
    app.made(idea("Draft", "kept as a draft"));
    app.made(json!({ "op": "approve", "planRevision": app.plan_revision() }));
    let changed = format!(
        "{}- [ ] **2. Added later.** <!-- id: zz99 -->\n",
        plans
            .text
            .lock()
            .unwrap()
            .replace("Keep the heading.", "Keep the heading bold.")
    );
    *plans.text.lock().unwrap() = changed;
    let dispatch =
        json!({ "op": "dispatch", "planRevision": app.plan_revision(), "host": "probe-host" });
    let Err(BoardError::ApprovalOutdated { changes, .. }) = app.change(dispatch.clone()) else {
        panic!("a plan changed since its approval is not dispatched")
    };
    assert_eq!(
        changes,
        [
            json!({ "kind": "edited", "itemId": "aa11", "title": "1. Keep the heading bold." }),
            json!({ "kind": "added", "itemId": "zz99", "title": "2. Added later." }),
        ]
    );
    assert_eq!(app.starting.count(), 0);
    app.made(json!({ "op": "approve", "planRevision": app.plan_revision() }));

    // A representative with guidance only never starts it; without the person's click no start.
    app.delegations
        .grant(&json!({ "representative": null, "level": "read" }))
        .expect("granted");
    let mut theirs = dispatch.clone();
    theirs["boardRevision"] = app.detail()["revision"].clone();
    let refused = app.boards.change(&app.project, "night", &theirs, false);
    assert!(
        matches!(refused, Err(BoardError::NotAuthorized { .. })),
        "{refused:?}"
    );
    assert_eq!(app.starting.count(), 0);
    // One that runs this very action dispatches it.
    app.delegations
        .grant(
            &json!({ "representative": null, "actions": ["board.dispatch"], "level": "execute" }),
        )
        .expect("granted");
    let sent = app
        .boards
        .change(&app.project, "night", &theirs, false)
        .expect("dispatched under the delegation");
    assert_eq!(sent["dispatched"]["shift"], "run-1");
    assert_eq!(app.starting.count(), 1);

    // After a restart the drafts, the approval and the shift are all there.
    let before = app.detail();
    let (_chat, councils) = councils_on(&computer, Arc::clone(&plans));
    let reopened = Boards::new(
        Parts {
            councils,
            delegations: Arc::clone(&app.delegations),
            plans: Arc::clone(&plans) as Arc<dyn nightshift_application::app::council::PlanFiles>,
            starts: Arc::clone(&app.starting) as Arc<dyn Starts>,
            sink: Arc::new(NoScreens),
        },
        computer.root.join("app"),
    );
    let after = reopened.detail(&app.project, "night").expect("it reads");
    assert_eq!(after, before);
    assert_eq!(proposal(&after, "Draft")["state"], "open");
}

/// The project's plan at `key` titled `title`, and its folder's name after.
fn retitled(computer: &Computer, key: &str, title: &str) -> String {
    let site =
        nightshift_application::project::site::Site::open(&computer.root.join("harbor"), None)
            .unwrap();
    let plan = nightshift_application::planning::plans::exact(&site, key).expect("the plan waits");
    std::fs::write(plan.list(&site), COUNCIL_PLAN.replacen("night", title, 1)).unwrap();
    nightshift_application::planning::plans::follow_title(&site, &plan)
        .expect("the folder follows")
        .key
}

fn plan_folder(computer: &Computer, key: &str) {
    let site =
        nightshift_application::project::site::Site::open(&computer.root.join("harbor"), None)
            .unwrap();
    nightshift_application::planning::plans::create(&site, key, COUNCIL_PLAN, None)
        .expect("the plan is made");
}

#[test]
fn what_the_app_keeps_for_a_plan_goes_with_it_whoever_renames_it() {
    use nightshift_application::app::who_works;
    let computer = Computer::new("plan-renamed");
    computer.install_all();
    let plans = Arc::new(NsPlans);
    let app = boards_on(&computer, &plans);
    plan_folder(&computer, "draft");
    let council = app
        .councils
        .start(&app.project, "draft", &[seated("probe-host", None)], None)
        .expect("the council starts");
    let mut change = idea("Write the guide", "Verify: the guide reads.");
    change["boardRevision"] = json!(0);
    app.boards
        .change(&app.project, "draft", &change, true)
        .expect("the proposal is added");
    let folder = computer.root.join("harbor");
    let suggestion = json!({ "op": "suggest", "items": [{ "item": "aa11", "why": "It wrote the last guide." }] });
    who_works::change(&folder, &app.project, "draft", &suggestion).expect("it is suggested");
    let holds = |app: &BoardApp, key: &str| {
        let listed = app.councils.list(Some(&app.project));
        assert_eq!(listed[0]["planKey"], key);
        let board = app.boards.detail(&app.project, key).expect("it reads");
        assert_eq!(proposal(&board, "Write the guide")["state"], "open");
        assert_eq!(board["councilId"], json!(council));
        let who = who_works::of(&folder, &app.project, key).expect("it reads");
        assert_eq!(who["suggestions"][0]["item"], "aa11");
    };

    let now = retitled(&computer, "draft", "ليلة الإصدار");
    holds(&app, &now);
    // Another plan that takes the name left free has a board of its own.
    plan_folder(&computer, "draft");
    let other = app.boards.detail(&app.project, "draft").expect("it reads");
    assert_eq!(
        (&other["proposals"], &other["councilId"]),
        (&json!([]), &Value::Null)
    );

    // Renamed while the app is closed.
    let now = retitled(&computer, &now, "Ночь выпуска");
    let app = boards_on(&computer, &plans);
    app.councils.load().expect("the councils load");
    app.boards.load().expect("the boards load");
    holds(&app, &now);

    // Kept before either recorded whose plan it is.
    let store =
        nightshift_application::system::app_store::AppStore::open(&computer.root.join("app"))
            .unwrap();
    let (_, record) = store
        .all(nightshift_application::system::app_store::Records::Councils)
        .unwrap()
        .remove(0);
    let mut record: Value = serde_json::from_str(&record).unwrap();
    let plan = record.as_object_mut().unwrap().remove("planId").unwrap();
    store
        .put(
            nightshift_application::system::app_store::Records::Councils,
            &council,
            &record.to_string(),
        )
        .unwrap();
    store
        .move_board(&app.project, plan.as_str().unwrap(), &now)
        .unwrap();
    drop(store);
    let now = retitled(&computer, &now, "रिलीज़ की रात");
    let app = boards_on(&computer, &plans);
    app.councils.load().expect("the councils load");
    app.boards.load().expect("the boards load");
    holds(&app, &now);
    let now = retitled(&computer, &now, "发布之夜");
    holds(&app, &now);
}

#[test]
fn a_started_plan_is_told_from_one_that_waits_under_the_same_words() {
    let computer = Computer::new("plan-started");
    computer.install_all();
    project_with_a_run(&computer);
    let folder = computer.root.join("harbor");
    plan_folder(&computer, "c-2");
    let site = nightshift_application::project::site::Site::open(&folder, None).unwrap();
    let waits = nightshift_application::planning::plans::exact(&site, "c-2").unwrap();
    std::fs::write(waits.list(&site), COUNCIL_PLAN.replacen("night", "C++", 1)).unwrap();
    let shift = folder.join(".nightshift/shifts/c");
    std::fs::create_dir_all(&shift).unwrap();
    lists::write_record(
        shift.join("punch-list.md"),
        COUNCIL_PLAN.replacen("night", "C#", 1),
    )
    .unwrap();
    std::fs::write(shift.join(".plan-id"), "id=0011223344556677\n").unwrap();
    let of = |key: &str| NsPlans.identity(&folder, key).unwrap();
    assert_eq!(of("c").as_deref(), Some("0011223344556677"));
    assert_eq!(of("c-2"), waits.identity(&site).map(|i| i.id));
}

#[test]
fn a_conversations_agent_reads_what_runs_and_what_waits_with_the_apps_links() {
    use nightshift_application::app::chat::SessionTools;
    use nightshift_application::app::look_up::LookUp;
    let computer = Computer::new("look-up");
    computer.install_all();
    let project = project_with_a_run(&computer);
    let state = computer.root.join("harbor/.nightshift");
    std::fs::write(
        state.join("shifts/night/runtime/shift-log.md"),
        "# Shift Log\n2026-12-15 23:16:06 (UTC+04:00) · item 1 started\n",
    )
    .unwrap();
    let parked = |id: &str, status: &str, title: &str| {
        let folder = state.join("inbox/decisions");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(
            folder.join(format!("a-{id}.md")),
            format!("---\nkind: decision\nid: {id}\nstatus: {status}\nrun: night\ncreated: 2026-12-15 20:00 (UTC+04:00)\n---\n# {title}\n\nKeep it as it is.\n"),
        )
        .unwrap();
    };
    parked("op3n", "open", "Keep the **old** name?");
    parked("d0ne", "approved", "Use the new colour?");

    let (chat, councils) = councils_on(&computer, MemoryPlans::new(COUNCIL_PLAN));
    let tools = LookUp::new(&chat, &councils);
    let session = probe_session(&chat);
    let ask = |name: &str, args: Value| {
        tools
            .call(&session, name, args.as_object().expect("arguments"))
            .expect("a look-up tool")
    };

    let now = ask("overview", json!({})).expect("the records read");
    let shift = &now["running"][0];
    assert_eq!(shift["workingOn"], "Keep the heading.");
    assert_eq!(shift["link"], format!("/projects/{project}/shifts/night"));
    assert_eq!(shift["lastActivity"], "2026-12-15 23:16:06 (UTC+04:00)");
    assert_eq!(now["projects"][0]["openDecisions"]["total"], 1);
    assert_eq!(now["counts"]["running"], 1);
    assert_eq!(now["counts"]["openDecisions"], 1);

    let open = ask("decisions", json!({ "project": "Harbor" })).expect("they read");
    assert_eq!(
        (&open["total"], &open["decisions"][0]["decision"]),
        (&json!(1), &json!("Keep the old name?"))
    );
    let link = open["decisions"][0]["link"].as_str().expect("a link");
    let whole = ask("read", json!({ "link": link })).expect("the decision reads");
    assert!(
        whole["text"]
            .as_str()
            .is_some_and(|t| t.contains("as it is")),
        "{whole}"
    );

    // A name no project has is told, with the ones there are, rather than answered as nothing.
    let unknown = ask("shifts", json!({ "project": "pier" })).expect_err("no such project");
    assert!(unknown.contains("harbor"), "{unknown}");
    // So is a state no decision can be in.
    let unknown = ask("decisions", json!({ "state": "waiting" })).expect_err("no such state");
    assert!(unknown.contains("open, answered, all"), "{unknown}");
    assert!(ask("take_there", json!({ "link": link })).is_err());
}

#[test]
fn an_agent_tells_two_projects_of_the_same_name_apart() {
    use nightshift_application::app::chat::SessionTools;
    use nightshift_application::app::look_up::LookUp;
    let computer = Computer::new("same-name");
    computer.install_all();
    for folder in ["ann", "ben"] {
        let project = computer.root.join(folder).join("harbor");
        std::fs::create_dir_all(project.join(".nightshift")).unwrap();
        std::fs::write(project.join(".nightshift/state-version"), "5\n").unwrap();
        std::fs::write(project.join("Makefile"), format!("{folder}:\n\ttrue\n")).unwrap();
        nightshift_application::app::projects::add(&project.display().to_string(), false)
            .expect("the project is listed");
    }
    let (chat, councils) = councils_on(&computer, MemoryPlans::new(COUNCIL_PLAN));
    let tools = LookUp::new(&chat, &councils);
    let session = probe_session(&chat);
    let ask = |name: &str, args: Value| {
        tools
            .call(&session, name, args.as_object().expect("arguments"))
            .expect("a look-up tool")
    };

    let found = ask("find", json!({ "request": "harbor" })).expect("it answers");
    let mut titles: Vec<&str> = found["best"]
        .as_array()
        .unwrap()
        .iter()
        .map(|place| place["title"].as_str().unwrap())
        .collect();
    titles.sort_unstable();
    assert_eq!(titles, ["harbor \u{b7} ann", "harbor \u{b7} ben"]);

    // The name both have asks which one is meant; the fuller one names it.
    let both = ask("project_commands", json!({ "project": "harbor" })).expect_err("two have it");
    assert!(both.contains(&titles.join(", ")), "{both}");
    let one = ask(
        "project_commands",
        json!({ "project": "harbor \u{b7} ben" }),
    )
    .expect("one");
    assert_eq!(one["makeTargets"], json!(["ben"]));
}

#[test]
fn the_overview_of_every_project_lists_the_processes_once() {
    let computer = Computer::new("one-listing");
    let asked = computer.root.join("asked");
    let ps = computer.root.join("bin/ps");
    let script = format!(
        "#!/bin/sh\necho \"$*\" >> '{}'\nPATH=/usr/bin:/bin\nexec ps \"$@\"\n",
        asked.display()
    );
    std::fs::write(&ps, script).unwrap();
    std::fs::set_permissions(&ps, std::fs::Permissions::from_mode(0o755)).unwrap();
    let worker = format!("s1\nclaude\n1\n\n{}\n\n", std::process::id());
    for name in ["harbor", "pier", "cove"] {
        let state = computer.root.join(name).join(".nightshift");
        std::fs::create_dir_all(state.join("shifts/night/runtime")).unwrap();
        for (file, text) in [
            ("state-version", "5\n"),
            (
                "shifts/night/punch-list.md",
                "# Punch List — night\n\n## Items\n\n- [ ] **1. Keep the heading.** <!-- id: aa11 -->\n",
            ),
            ("shifts/night/runtime/.shift-armed", ""),
            ("shifts/night/runtime/.shift-lease", worker.as_str()),
        ] {
            lists::write_record(state.join(file), text).unwrap();
        }
        let path = computer.root.join(name).display().to_string();
        nightshift_application::app::projects::add(&path, false).expect("the project is listed");
    }
    let page = nightshift_application::app::overview::every_project().expect("the list reads");
    assert_eq!(page["running"].as_array().unwrap().len(), 3, "{page:#}");
    let listings = std::fs::read_to_string(&asked)
        .unwrap_or_default()
        .lines()
        .filter(|line| line.starts_with("-ax -o pid= -o uid="))
        .count();
    // macOS says it without a program being started.
    let needed = usize::from(cfg!(not(target_os = "macos")));
    assert_eq!(listings, needed);
}

/// Six projects: one running, one with decisions, one with drafts and findings, one stopped with a
/// message, an empty one, and one whose snag log nobody may open.
fn six_projects(computer: &Computer) {
    let write = |project: &str, rel: &str, text: &[u8]| {
        let file = computer.root.join(project).join(".nightshift").join(rel);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        lists::write_record(file, text).unwrap();
    };
    let decision = |priority: &str, title: &str| {
        format!("---\nkind: decision\nstatus: open\npriority: {priority}\ntags: docs\ncreated: 2026-12-15 20:00 (UTC+04:00)\n---\n# {title}\n\nYes.\n")
    };
    let draft = |priority: &str, title: &str| {
        format!("---\nkind: draft\nstatus: open\npriority: {priority}\ncreated: 2026-12-15 20:00 (UTC+04:00)\n---\n# {title}\n")
    };
    let list = |name: &str| {
        format!("# Punch List — {name}\n\n## Items\n\n- [ ] **1. Keep the heading.** <!-- id: aa11 -->\n")
    };
    project_with_a_run(computer);
    for name in ["pier", "cove", "reef", "dune", "wreck"] {
        write(name, "state-version", b"5\n");
    }
    write(
        "pier",
        "inbox/decisions/hash-the-tokens-ab12.md",
        decision("critical", "Hash the tokens?").as_bytes(),
    );
    write(
        "pier",
        "inbox/decisions/rename-it-cd34.md",
        decision("", "Rename it?").as_bytes(),
    );
    write(
        "cove",
        "staging/drafts/tide-table-ef56.md",
        draft("high", "Show the tide table").as_bytes(),
    );
    write(
        "cove",
        "staging/drafts/quiet-hours-gh78.md",
        draft("", "Quiet hours").as_bytes(),
    );
    write(
        "cove",
        "inbox/snag-log.md",
        "# Snag Log\n\n---\n\n- The bell rings twice · at night\n- Old · fixed in abc1234\n"
            .as_bytes(),
    );
    write("reef", "shifts/dusk/punch-list.md", list("dusk").as_bytes());
    write("reef", "shifts/dusk/STOP", b"");
    write("reef", "shifts/dusk/inbox/messages.md", "# Messages\n\n## Owner · 2026-12-15 10:00:00 (UTC+04:00)\n\nCarry on.\n\n## Worker · 2026-12-15 11:00:00 (UTC+04:00)\n\nWhich colour should the buoy be?\n".as_bytes());
    write(
        "wreck",
        "inbox/snag-log.md",
        b"# Snag Log\n\n---\n\n- The hold is wet\n",
    );
    let closed = computer.root.join("wreck/.nightshift/inbox/snag-log.md");
    std::fs::set_permissions(closed, std::fs::Permissions::from_mode(0o000)).unwrap();
    for name in ["pier", "cove", "reef", "dune", "wreck"] {
        let path = computer.root.join(name).display().to_string();
        nightshift_application::app::projects::add(&path, true).expect("the project is listed");
    }
}

/// The projects page's own answer keeps the projects that can be read, and says what a running shift
/// uses.
fn projects_page(computer: &Computer) {
    let night = Site::open(&computer.root.join("harbor"), Some("night".to_owned()));
    let used = night
        .expect("a site")
        .path("computer-use")
        .expect("a place");
    std::fs::create_dir_all(&used).unwrap();
    let now = nightshift_application::system::clock::epoch_millis();
    let sample = format!("{now}\t5000\t150\t-\t2\t0\n");
    std::fs::write(used.join("samples.tsv"), sample).unwrap();
    let page = nightshift_application::app::overview::every_project().expect("the list reads");
    assert_eq!(page["projects"].as_array().unwrap().len(), 5);
    assert_eq!(page["unreadable"][0]["project"], "wreck");
    for project in page["projects"].as_array().unwrap() {
        let expected = if project["project"] == "harbor" {
            json!({ "memory": 5000, "processor": 1.5, "agents": 2, "memoryAtMost": true })
        } else {
            Value::Null
        };
        assert_eq!(project["computer"], expected, "{project}");
    }
    // Settings nobody can read are said on the page, and what waits in the project still is.
    let settings = computer.root.join("cove/.nightshift/rules.json");
    std::fs::write(settings, "{ \"shift\": ").unwrap();
    let page = nightshift_application::app::overview::every_project().expect("the list reads");
    let damaged: Vec<(&Value, &Value)> = page["projects"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|p| p["settingsDamaged"] == true)
        .map(|p| (&p["project"], &p["openFindings"]["total"]))
        .collect();
    assert_eq!(damaged, [(&json!("cove"), &json!(1))]);
}

#[test]
fn an_overview_counts_every_project_says_what_matters_most_and_names_the_one_it_cannot_read() {
    use nightshift_application::app::chat::SessionTools;
    use nightshift_application::app::look_up::LookUp;
    let computer = Computer::new("six");
    computer.install_all();
    let plugin =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../plugins/nightshift");
    std::env::set_var("NIGHTSHIFT_PLUGIN_ROOT", plugin);
    six_projects(&computer);
    let (chat, councils) = councils_on(&computer, MemoryPlans::new(COUNCIL_PLAN));
    let tools = LookUp::new(&chat, &councils);
    let session = probe_session(&chat);
    let ask = |name: &str, args: Value| {
        tools
            .call(&session, name, args.as_object().expect("arguments"))
            .expect("a look-up tool")
            .expect("it answers")
    };

    let now = ask("overview", json!({}));
    let counts = &now["counts"];
    for (what, count) in [
        ("projects", 6),
        ("running", 1),
        ("openDecisions", 2),
        ("openFindings", 1),
        ("unansweredMessages", 1),
        ("drafts", 2),
    ] {
        assert_eq!(counts[what], count, "{what}: {now:#}");
    }
    assert_eq!(now["couldNotBeRead"][0]["project"], "wreck", "{now:#}");
    let needs: Vec<(&str, &str)> = now["needsThePersonMost"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| (n["project"].as_str().unwrap(), n["what"].as_str().unwrap()))
        .collect();
    let at = |what: &str| needs.iter().position(|(_, w)| *w == what);
    let critical = at("Hash the tokens?").expect("the critical decision is among them");
    let message = at("Which colour should the buoy be?").expect("the message is among them");
    let finding = at("The bell rings twice").expect("the finding is among them");
    assert!(critical < message && message < finding, "{needs:?}");
    // What is wrong in every project is said once, with all of their names.
    let missing = needs
        .iter()
        .filter(|(_, what)| what.starts_with("Codex has no Nightshift plugin"))
        .collect::<Vec<_>>();
    assert_eq!(missing.len(), 1, "{needs:?}");
    assert!(missing[0].0.contains("harbor, pier, cove"), "{needs:?}");
    let cove = now["projects"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["project"] == "cove")
        .unwrap();
    assert_eq!(
        cove["draftsWaiting"]["byPriority"],
        json!([{ "priority": "High", "count": 1 }, { "priority": "none set", "count": 1 }])
    );

    // Narrowed by a priority's name, by a tag, by words and by a project.
    let critical = ask("decisions", json!({ "priority": "Critical" }));
    assert_eq!(
        (&critical["total"], &critical["decisions"][0]["project"]),
        (&json!(1), &json!("pier"))
    );
    assert_eq!(ask("decisions", json!({ "priority": "none" }))["total"], 1);
    assert_eq!(ask("decisions", json!({ "tag": "bug" }))["total"], 0);
    let misspelled = json!({ "tag": "bgu" });
    let unknown = tools
        .call(&session, "decisions", misspelled.as_object().unwrap())
        .expect("a look-up tool")
        .expect_err("no such tag");
    assert!(unknown.contains("bug"), "{unknown}");
    let found = ask("findings", json!({ "words": "bell" }));
    assert_eq!(
        (&found["total"], &found["couldNotBeRead"][0]["project"]),
        (&json!(1), &json!("wreck"))
    );
    let bell = ask("read", json!({ "link": found["findings"][0]["link"] }));
    assert_eq!(bell["seen"], "at night");
    let drafts = ask("drafts", json!({ "project": "cove" }));
    assert_eq!(drafts["drafts"][0]["draft"], "Show the tide table");
    let whole = ask("read", json!({ "link": drafts["drafts"][0]["link"] }));
    assert_eq!(whole["draft"], "Show the tide table");

    projects_page(&computer);
    std::env::remove_var("NIGHTSHIFT_PLUGIN_ROOT");
}

/// A screen that can be closed.
struct Closing(std::sync::atomic::AtomicUsize);

impl Sink for Closing {
    fn publish(&self, _: &Value) {}
    fn listeners(&self) -> usize {
        self.0.load(std::sync::atomic::Ordering::SeqCst)
    }
}

#[test]
fn a_decision_is_answered_with_no_screen_open_only_when_the_person_allowed_it() {
    let computer = Computer::new("no-screen");
    computer.install_all();
    let plugin =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../plugins/nightshift");
    std::env::set_var("NIGHTSHIFT_PLUGIN_ROOT", plugin);
    std::fs::write(
        computer.home().join(".gitconfig"),
        "[user]\n\tname = Mina\n",
    )
    .unwrap();
    six_projects(&computer);
    let screen = Arc::new(Closing(std::sync::atomic::AtomicUsize::new(1)));
    let sink: Arc<dyn Sink> = screen.clone();
    let bridge = Arc::new(Bridge::new(Arc::clone(&sink)));
    let (spawner, _) = recording_spawner();
    let app = computer.root.join("app");
    let chat = Chat::new(
        sink,
        Arc::clone(&bridge),
        spawner,
        app.clone(),
        "http://127.0.0.1:1".into(),
    );
    let delegations = Delegations::new(&chat, app);
    let session = probe_session(&chat);
    let action = |key: &str| json!({ "key": key, "kind": "write", "description": "x", "arguments": { "type": "object", "properties": {}, "required": [], "additionalProperties": false } });
    bridge.report(
        "screen-1",
        vec![action("decision.answer"), action("runs.stop")],
    );
    screen.0.store(0, std::sync::atomic::Ordering::SeqCst);
    let door = chat.door(&session);
    assert_eq!(
        door.tools().len(),
        1,
        "only what runs without a screen stays"
    );

    let pier = nightshift_application::app::projects::list()
        .expect("the list reads")
        .1
        .into_iter()
        .find(|p| p.name == "pier")
        .expect("pier is listed");
    let answer = |idem: &str, words: &str| {
        chat.door(&session).call(json!({ "key": "decision.answer", "idempotencyKey": idem,
            "args": { "projectId": pier.id, "decisionId": "ab12", "answer": "answer", "note": words, "priority": "Low" } }))
    };
    let file = computer
        .root
        .join("pier/.nightshift/inbox/decisions/hash-the-tokens-ab12.md");
    let before = std::fs::read_to_string(&file).unwrap();
    assert!(answer("one", "Yes, with a salt.").is_err());
    assert_eq!(std::fs::read_to_string(&file).unwrap(), before);

    delegations
        .grant(
            &json!({ "actions": ["decision.answer"], "decisions": true, "projects": [pier.id], "level": "execute" }),
        )
        .expect("the person allows it");
    // A plan nobody has is never started by a misspelled name, and nothing else of the call is done.
    let refused = chat
        .door(&session)
        .call(json!({ "key": "decision.answer", "idempotencyKey": "plan",
            "args": { "projectId": pier.id, "decisionId": "ab12", "answer": "follow-up", "plan": "Nite", "priority": "Low" } }))
        .expect("it is heard");
    assert_eq!(refused["status"], "failed", "{refused:#}");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), before);
    assert!(!computer.root.join("pier/.nightshift/plans/nite").exists());
    let receipt = answer("two", "Yes, with a salt.").expect("it runs");
    assert_eq!(receipt["status"], "executed", "{receipt:#}");
    assert_eq!(receipt["result"]["priority"], "low");
    let after = std::fs::read_to_string(&file).unwrap();
    assert!(after.contains("status: answered") && after.contains("Yes, with a salt."));
    let again = answer("three", "No.").expect("it is heard");
    assert_eq!(again["status"], "failed");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), after);
    assert_eq!(delegations.receipts().expect("the receipts read").len(), 3);
    std::env::remove_var("NIGHTSHIFT_PLUGIN_ROOT");
}

#[test]
fn a_call_the_person_is_asked_about_comes_back_with_their_answer_and_a_yes_ends_with_the_conversation(
) {
    use nightshift_domain::delegation::Authority;
    let computer = Computer::new("asked");
    let screen = Arc::new(OneScreen(Mutex::new(Vec::new())));
    let sink: Arc<dyn Sink> = screen.clone();
    let bridge = Arc::new(Bridge::new(Arc::clone(&sink)));
    let app = computer.root.join("app");
    let opened = || {
        let (spawner, _) = recording_spawner();
        let chat = Chat::new(
            Arc::clone(&sink),
            Arc::clone(&bridge),
            spawner,
            app.clone(),
            "http://127.0.0.1:1".into(),
        );
        chat.load().expect("the conversations load");
        let delegations = Delegations::new(&chat, app.clone());
        (chat, delegations)
    };
    let (chat, delegations) = opened();
    let session = probe_session(&chat);
    bridge.report("screen-1", vec![json!({ "key": "draft.save", "kind": "write", "description": "x",
        "arguments": { "type": "object", "properties": {}, "required": [], "additionalProperties": false } })]);
    let yes = delegations
        .grant(&json!({ "conversation": session, "actions": ["draft.save"], "level": "execute" }))
        .expect("the person allows it here");

    let asked = {
        let (screen, bridge) = (Arc::clone(&screen), Arc::clone(&bridge));
        let delegation = yes.id.clone();
        std::thread::spawn(move || {
            let call = loop {
                let heard = screen
                    .0
                    .lock()
                    .unwrap()
                    .iter()
                    .find(|e| e["type"] == json!("catalog-call"))
                    .cloned();
                if let Some(event) = heard {
                    break event["callId"].as_str().unwrap().to_owned();
                }
                std::thread::sleep(Duration::from_millis(5));
            };
            let said = |status: &str, behind: Value| json!({ "key": "draft.save", "idempotencyKey": "k", "status": status, "onBehalf": behind });
            bridge
                .resolve(&call, said("awaiting-approval", json!({})), None)
                .expect("it is asked");
            std::thread::sleep(Duration::from_millis(50));
            bridge
                .resolve(
                    &call,
                    said("executed", json!({ "delegation": delegation })),
                    None,
                )
                .expect("it ran");
        })
    };
    let receipt = chat
        .door(&session)
        .call(json!({ "key": "draft.save", "args": {}, "idempotencyKey": "k" }))
        .expect("the person answers");
    asked.join().expect("the screen answered");
    assert_eq!(receipt["status"], "executed");
    assert_eq!(receipt["onBehalf"]["delegation"], json!(yes.id));

    let request = |conversation: &str| nightshift_domain::delegation::Request {
        representative: None,
        action: "draft.save".into(),
        project_id: None,
        session_ids: Vec::new(),
        conversation: Some(conversation.to_owned()),
    };
    let decided = |delegations: &Delegations, conversation: &str| {
        delegations
            .authority(&request(conversation))
            .expect("it is decided")
            .authority
    };
    assert_eq!(decided(&delegations, &session), Authority::Run);
    assert_eq!(decided(&delegations, "another"), Authority::Ask);
    // The app closes, and with it the conversation; opened again, the yes is over.
    let (_chat, delegations) = opened();
    assert_eq!(decided(&delegations, &session), Authority::Ask);
    let ended = delegations.list().expect("they read");
    assert!(ended[0].revoked_at.is_some(), "{ended:?}");
}

#[test]
fn an_answer_after_the_agent_stopped_waiting_still_counts_and_is_told_to_it() {
    use nightshift_application::app::catalog::Caller;
    let computer = Computer::new("late-answer");
    computer.install_all();
    let screen = Arc::new(OneScreen(Mutex::new(Vec::new())));
    let sink: Arc<dyn Sink> = screen.clone();
    let bridge = Arc::new(Bridge::new(Arc::clone(&sink)));
    let (spawner, _, lines) = hearing_spawner();
    let app = computer.root.join("app");
    let chat = Chat::new(
        sink,
        Arc::clone(&bridge),
        spawner,
        app,
        "http://127.0.0.1:1".into(),
    );
    let seat = Seat::parse("claude").expect("a seat");
    let started = chat
        .start(&seat, Purpose::Assistant, None)
        .expect("a session");
    bridge.report("screen-1", Vec::new());
    let descriptor =
        json!({ "key": "draft.save", "kind": "write", "description": "Keep a draft." });
    let receipt =
        |status: &str| json!({ "key": "draft.save", "idempotencyKey": "k", "status": status });
    let asked = {
        let (screen, bridge) = (Arc::clone(&screen), Arc::clone(&bridge));
        let held = json!({ "descriptor": descriptor, "mode": "approve", "about": { "projectId": "p1", "records": ["Night mode"] } });
        std::thread::spawn(move || loop {
            let heard = screen
                .0
                .lock()
                .unwrap()
                .iter()
                .find(|e| e["type"] == json!("catalog-call"))
                .cloned();
            if let Some(event) = heard {
                let id = event["callId"].as_str().unwrap().to_owned();
                bridge
                    .resolve(&id, receipt("awaiting-approval"), Some(held))
                    .expect("it is asked");
                return id;
            }
            std::thread::sleep(Duration::from_millis(5));
        })
    };
    let caller = Caller {
        session_id: started.id.clone(),
        title: started.title,
        host: started.host,
        model: None,
        project_id: None,
        representative: None,
        waits: Duration::from_millis(50),
    };
    let call =
        json!({ "key": "draft.save", "args": { "title": "Night mode" }, "idempotencyKey": "k" });
    let first = bridge.call(&call, Some(&caller)).expect("it is answered");
    let id = asked.join().expect("the screen asked");
    assert_eq!(first["status"], "awaiting-approval");
    let held = bridge.held();
    assert_eq!(held.len(), 1);
    assert_eq!(held[0]["sessionId"], json!(started.id));
    // The agent makes it again under another key: the person is still asked once.
    let mut again = call.clone();
    again["idempotencyKey"] = json!("k2");
    bridge.call(&again, Some(&caller)).expect("it is answered");
    assert_eq!(bridge.held().len(), 1);

    bridge
        .answer(&id, "once", || Ok::<_, String>(()))
        .expect("a screen carries it out");
    bridge
        .resolve(&id, receipt("executed"), None)
        .expect("it ran");
    assert_eq!(bridge.held(), [] as [serde_json::Value; 0]);
    let told = heard(&lines, 1)[0]["message"]["content"].to_string();
    assert!(told.contains("allowed it, and it is done"), "{told}");
    let kept = kept_of(&chat, &started.id, "approval");
    assert_eq!(kept.len(), 1);
    assert_eq!(
        (&kept[0]["answer"], &kept[0]["done"]),
        (&json!("once"), &json!(true))
    );
    assert_eq!(kept[0]["about"]["records"], json!(["Night mode"]));
    assert!(
        kept_of(&chat, &started.id, "message").is_empty(),
        "nothing is put in the person's mouth"
    );
}

#[test]
fn a_conversation_asks_as_its_own_mode_says_and_an_open_ask_it_no_longer_makes_goes_ahead() {
    use nightshift_domain::delegation::{AskBefore, Authority, Request};
    let computer = Computer::new("ask-mode");
    let screen = Arc::new(OneScreen(Mutex::new(Vec::new())));
    let sink: Arc<dyn Sink> = screen.clone();
    let bridge = Arc::new(Bridge::new(Arc::clone(&sink)));
    let (spawner, _) = recording_spawner();
    let app = computer.root.join("app");
    let chat = Chat::new(
        sink,
        Arc::clone(&bridge),
        spawner,
        app.clone(),
        "http://127.0.0.1:1".into(),
    );
    let delegations = Delegations::new(&chat, app);
    let (session, other) = (probe_session(&chat), probe_session(&chat));
    bridge.report(
        "screen-1",
        vec![
            json!({ "key": "draft.save", "kind": "write" }),
            json!({ "key": "shift.stop", "kind": "write" }),
        ],
    );
    let decided = |conversation: &str, action: &str| {
        delegations
            .authority(&Request {
                representative: None,
                action: action.into(),
                project_id: None,
                session_ids: Vec::new(),
                conversation: Some(conversation.to_owned()),
            })
            .expect("it is decided")
            .authority
    };
    assert_eq!(decided(&session, "draft.save"), Authority::Ask);
    chat.ask_before(&session, AskBefore::Destructive)
        .expect("the person chose");
    assert_eq!(decided(&session, "draft.save"), Authority::Run);
    assert_eq!(decided(&session, "shift.stop"), Authority::Ask);

    let door = chat.door(&session);
    let caller = std::thread::spawn(move || {
        door.call(json!({ "key": "shift.stop", "args": {}, "idempotencyKey": "k" }))
    });
    let heard = |kind: &str| loop {
        let found = screen
            .0
            .lock()
            .unwrap()
            .iter()
            .find(|e| e["type"] == json!(kind))
            .cloned();
        if let Some(event) = found {
            break event;
        }
        std::thread::sleep(Duration::from_millis(5));
    };
    let id = heard("catalog-call")["callId"].as_str().unwrap().to_owned();
    let said = |status: &str| json!({ "key": "shift.stop", "status": status });
    bridge
        .resolve(
            &id,
            said("awaiting-approval"),
            Some(json!({ "mode": "approve" })),
        )
        .expect("it is asked");
    chat.ask_before(&session, AskBefore::Never)
        .expect("the person chose");
    assert_eq!(heard("catalog-answer")["approved"], json!(true));
    // The person's own yes, given at the same moment, does not make the change a second time.
    bridge
        .answer(&id, "once", || Ok::<_, String>(()))
        .expect("it is answered already");
    let answers = |e: &&Value| e["type"] == json!("catalog-answer");
    assert_eq!(screen.0.lock().unwrap().iter().filter(answers).count(), 1);
    bridge.resolve(&id, said("executed"), None).expect("it ran");
    let receipt = caller.join().unwrap().expect("it is answered");
    assert_eq!(receipt["status"], "executed");
    assert_eq!(
        decided(&other, "draft.save"),
        Authority::Ask,
        "another conversation keeps its own"
    );
}

/// A project where the plan "Evening work" waits, and the file that plan is written in.
fn evening_work(computer: &Computer) -> (PathBuf, PathBuf) {
    let plugin =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../plugins/nightshift");
    std::env::set_var("NIGHTSHIFT_PLUGIN_ROOT", plugin);
    let project = computer.root.join("harbor");
    std::fs::create_dir_all(project.join(".nightshift")).unwrap();
    std::fs::write(project.join(".nightshift/state-version"), "5\n").unwrap();
    nightshift_application::app::plans::create(&project, &json!({ "name": "Evening work" }))
        .expect("the plan starts");
    let file = project.join(".nightshift/plans/evening-work/punch-list.md");
    (project, file)
}

#[test]
fn a_plan_records_when_it_was_made_and_an_edit_leaves_that_date() {
    use nightshift_application::app::{plan_edits, plans};
    let computer = Computer::new("plan-created");
    let (project, file) = evening_work(&computer);
    let identity = file.with_file_name(".plan-id");
    let written = std::fs::read_to_string(&identity).unwrap();
    let created = || {
        let plan = plans::plan(&project, "evening-work").expect("it reads");
        plan.created.expect("it has a date")
    };
    let made = created();
    assert!(written.contains(&format!("created={made}\n")), "{written}");

    let earlier = "2026-11-02T08:30:00Z";
    std::fs::write(&identity, written.replace(&made, earlier)).unwrap();
    let body = json!({ "op": "add", "title": "Light the lamp", "what": "Make it shine." });
    plan_edits::edit(&project, "evening-work", &body).expect("the edit is made");
    assert_eq!(created(), earlier);
}

#[test]
fn a_plan_is_edited_on_what_it_says_now_and_never_over_a_change_made_elsewhere() {
    use nightshift_application::app::plan_edits::{edit, extras, revision};
    use nightshift_application::app::plans::{self, PlansError};
    let computer = Computer::new("plan-edits");
    let (project, file) = evening_work(&computer);
    // A second plan of that name is refused, never answered with the first one.
    match plans::create(&project, &json!({ "name": "evening  Work" })) {
        Err(PlansError::Refused(Some(why))) => assert!(why.contains("another name"), "{why}"),
        other => panic!("it was taken for a new plan: {other:?}"),
    }
    let made = |body: Value| edit(&project, "evening-work", &body).expect("the edit is made");

    let lamp = made(json!({ "op": "add", "title": "Light the lamp", "what": "Make it shine." }));
    let id = lamp.item.expect("it has an id");
    made(
        json!({ "op": "add", "title": "Ring the bell", "what": "- After item 1.", "verify": "it rings", "place": 2 }),
    );
    // What is missing is named once the project asks for it, and not before.
    let quiet = extras(&project, "evening-work").expect("it reads");
    assert_eq!(quiet.lacks, json!([]));
    std::fs::write(
        project.join(".nightshift/rules.json"),
        r#"{ "planWarnings": { "noGates": "on", "noEvidence": "on" } }"#,
    )
    .unwrap();
    let before = extras(&project, "evening-work").expect("it reads");
    let (lacks, text) = (before.lacks, before.text);
    assert_eq!(
        lacks,
        json!([{ "kind": "gates", "items": [] }, { "kind": "evidence", "items": [1, 2] }])
    );
    let read_at =
        revision(&nightshift_domain::plan_edit::item_written(&text, &id).expect("it is there"));

    // Someone edits the item in an editor after the page read it.
    lists::write_record(
        &file,
        text.replace("Make it shine.", "Make it shine all night."),
    )
    .unwrap();
    let change = |revision: &str| json!({ "op": "change", "item": id, "verify": "it shines", "revision": revision });
    match edit(&project, "evening-work", &change(&read_at)) {
        Err(PlansError::Changed(now)) => assert!(now.contains("all night"), "{now}"),
        other => panic!("it was written over: {other:?}"),
    }
    // An edit of another part is none of its business, and the person's choice then goes through.
    made(json!({ "op": "gates", "commands": ["npm test"] }));
    let now = lists::read_record(&file).unwrap();
    made(change(&revision(
        &nightshift_domain::plan_edit::item_written(&now, &id).unwrap(),
    )));
    made(json!({ "op": "move", "item": 2, "place": 1 }));
    let whole = lists::read_record(&file).unwrap();
    assert!(whole.contains("  - Make it shine all night.\n  - Verify: it shines\n"));
    assert!(whole.contains("- `npm test`") && whole.contains("  - After item 2.\n"));
    // How the shift works is on the plan, over the project's rules and what every shift starts with.
    std::fs::write(
        project.join(".nightshift/rules.json"),
        r#"{ "shift": { "verificationProfile": "strict" }, "askOwner": { "mode": "ask", "waitMinutes": 7, "onTimeout": "wait" } }"#,
    )
    .unwrap();
    let shift = || extras(&project, "evening-work").unwrap().shift;
    assert_eq!(
        shift()["checks"],
        json!({ "value": { "kind": "item", "count": null }, "source": "project" })
    );
    assert_eq!(
        shift()["questions"]["value"],
        json!({ "ask": true, "minutes": 7, "onTimeout": "wait" })
    );
    made(json!({ "op": "shift", "checks": { "kind": "items", "count": 2 }, "hours": 3 }));
    assert_eq!(
        shift()["checks"],
        json!({ "value": { "kind": "items", "count": 2 }, "source": "plan" })
    );
    assert_eq!(shift()["hours"], json!({ "value": 3, "source": "plan" }));
    assert_eq!(shift()["questions"]["source"], "project");
    // They are kept beside the plan, never in its text.
    assert!(!lists::read_record(&file).unwrap().contains("Checks:"));
    let kept: Value = serde_json::from_str(
        &std::fs::read_to_string(project.join(".nightshift/plans/evening-work/rules.json"))
            .unwrap(),
    )
    .unwrap();
    assert_eq!(
        kept["shift"],
        json!({ "verificationProfile": "custom", "verificationEvery": "2 items", "hours": 3 })
    );
    made(json!({ "op": "remove", "item": id }));
    assert_eq!(
        plans::plan(&project, "evening-work").unwrap().items.len(),
        1
    );
    for wrong in [
        json!({ "op": "add" }),
        json!({ "op": "burn", "item": 1 }),
        json!({ "op": "remove", "item": 9 }),
        json!({ "op": "shift", "checks": { "kind": "items" } }),
    ] {
        assert!(edit(&project, "evening-work", &wrong).is_err(), "{wrong}");
    }
    std::env::remove_var("NIGHTSHIFT_PLUGIN_ROOT");
}

#[test]
fn a_plan_with_no_gates_takes_commands_and_plain_words() {
    use nightshift_application::app::plan_edits::edit;
    use nightshift_application::app::plans::PlansError;
    let computer = Computer::new("first-gate");
    let (project, file) = evening_work(&computer);
    let none = json!({ "op": "gates", "text": "" });
    edit(&project, "evening-work", &none).expect("the gates go");
    let at = nightshift_application::app::plan_edits::revision("");
    let first = json!({ "op": "gates", "text": "- `npm test`\n- Open the page and read it.", "revision": at });
    edit(&project, "evening-work", &first).expect("the first gate is written");
    let whole = lists::read_record(&file).unwrap();
    assert!(
        whole.contains("## Gates\n\n- `npm test`\n- Open the page and read it.\n"),
        "{whole}"
    );
    // A page that read the plan before it had gates writes nothing over it.
    match edit(&project, "evening-work", &first) {
        Err(PlansError::Changed(now)) => assert!(now.contains("npm test"), "{now}"),
        other => panic!("it was written over: {other:?}"),
    }
    std::env::remove_var("NIGHTSHIFT_PLUGIN_ROOT");
}

#[test]
fn an_item_its_writer_gave_no_id_goes_to_another_plan_by_its_place() {
    use nightshift_application::app::plan_edits::edit;
    use nightshift_application::app::plans;
    let computer = Computer::new("item-by-place");
    let (project, file) = evening_work(&computer);
    let bell = json!({ "op": "add", "title": "Ring the bell" });
    let id = edit(&project, "evening-work", &bell)
        .expect("the item is added")
        .item
        .expect("it has an id");
    let mark = format!(" <!-- id: {id} -->");
    let listed = lists::read_record(&file).unwrap();
    assert!(listed.contains(&mark), "{listed}");
    lists::write_record(&file, listed.replace(&mark, "")).unwrap();
    let to_harbour = json!({ "op": "item", "item": 1, "to": "Harbour" });
    let moved = plans::manage(&project, "evening-work", &to_harbour).expect("it moves");
    assert_eq!(moved, plans::Managed::Item("harbour".into()));
    assert_eq!(plans::plan(&project, "harbour").unwrap().items.len(), 1);
    std::env::remove_var("NIGHTSHIFT_PLUGIN_ROOT");
}

/// Where `connection` of `agent` stands among the person's.
fn entry_in(agent: &Value, connection: &str) -> Option<String> {
    agent["connections"]
        .as_array()?
        .iter()
        .find(|c| c["id"] == json!(connection))
        .and_then(|c| c["entry"].as_str().map(str::to_owned))
}

const SIGNED_OUT: &[(&str, &str)] = &[
    ("--version", "echo '2.1.3 (Claude Code)'"),
    ("auth", r#"echo '{"loggedIn": false}'; exit 1"#),
];

#[test]
fn a_sign_in_found_once_stays_until_the_person_removes_it_and_comes_back_only_when_added() {
    let computer = Computer::new("entries-sign-in");
    computer.install_all();
    let found = agents::agent("claude").expect("read");
    assert_eq!(entry_in(&found, "sign-in").as_deref(), Some("added"));
    assert_eq!(entry_in(&found, "api-key").as_deref(), Some("absent"));

    computer.cli("claude", SIGNED_OUT);
    let out = agents::agent("claude").expect("read");
    assert_eq!(out["signedIn"], json!("no"));
    assert_eq!(entry_in(&out, "sign-in").as_deref(), Some("added"));

    let removed = agents::remove_connection("claude", "sign-in").expect("removed");
    assert_eq!(entry_in(&removed, "sign-in").as_deref(), Some("removed"));
    computer.install_all();
    let again = agents::agent("claude").expect("read");
    assert_eq!(again["signedIn"], json!("yes"));
    assert_eq!(entry_in(&again, "sign-in").as_deref(), Some("removed"));
    // A record that names it still runs on it.
    assert_eq!(
        agents::environment_for("claude", Some("sign-in")).expect("it runs"),
        []
    );
    let added = agents::add_sign_in("claude", "sign-in").expect("added");
    assert_eq!(entry_in(&added, "sign-in").as_deref(), Some("added"));
    assert!(agents::add_sign_in("claude", "api-key").is_err());
}

#[test]
fn an_agent_nobody_signed_in_to_has_no_entry_until_one_is_added() {
    let computer = Computer::new("entries-none");
    computer.cli("claude", SIGNED_OUT);
    for host in ["claude", "codex"] {
        let agent = agents::agent(host).expect("read");
        assert_eq!(entry_in(&agent, "sign-in").as_deref(), Some("absent"));
    }
    // Its first key is what it runs on, since nothing else can.
    let key = "sk-ant-work-secret";
    let agent = agents::put_connection(
        "claude",
        "work",
        &json!({ "label": "Work", "keyVariable": "ANTHROPIC_API_KEY", "key": key }),
    )
    .expect("added with its key");
    assert_eq!(agent["defaultConnection"], json!("work"));
    assert_eq!(agent["connection"], json!("api-key"));
    let kept = std::fs::read_to_string(computer.home().join(".config/nightshift/agents.json"))
        .expect("kept");
    assert!(!kept.contains(key) && !agent.to_string().contains(key));
}

#[test]
fn an_agent_takes_several_api_keys_beside_its_sign_in_each_with_its_own_name() {
    let computer = Computer::new("entries-keys");
    computer.install_all();
    let (first, second) = ("sk-ant-first-secret", "sk-ant-second-secret");
    let settings = |label: &str| json!({ "label": label, "keyVariable": "ANTHROPIC_API_KEY", "environment": {} });
    let with_key = |label: &str, key: &str| {
        let mut body = settings(label);
        body["key"] = json!(key);
        body
    };
    // A key that is none is refused, and leaves no entry behind.
    assert!(agents::put_connection("claude", "work", &with_key("Work", "short")).is_err());
    let before = agents::agent("claude").expect("read");
    assert_eq!(entry_in(&before, "work"), None);

    agents::put_connection("claude", "api-key", &with_key("One", first)).expect("the first");
    agents::set_default_connection("claude", Some("sign-in")).expect("chosen");
    let both = agents::put_connection("claude", "work", &with_key("Two", second)).expect("another");
    assert_eq!(both["defaultConnection"], json!("sign-in"));
    let named = agents::put_connection("claude", "work", &settings("Client")).expect("renamed");
    let work = named["connections"]
        .as_array()
        .and_then(|all| all.iter().find(|c| c["id"] == json!("work")))
        .expect("it is there");
    assert_eq!(
        (&work["label"], &work["kind"], &work["hasKey"]),
        (&json!("Client"), &json!("api-key"), &json!(true))
    );
    let runs_on = |id| agents::environment_for("claude", Some(id)).expect("it runs");
    let variable = || "ANTHROPIC_API_KEY".to_owned();
    assert_eq!(runs_on("api-key"), [(variable(), first.to_owned())]);
    assert_eq!(runs_on("work"), [(variable(), second.to_owned())]);

    // An app started from a conversation of Claude's desktop app carries what makes Claude Code keep
    // its own sign-in: a launch on a key starts without it, and one on the sign-in as before.
    std::env::set_var("CLAUDE_CODE_ENTRYPOINT", "claude-desktop");
    assert_eq!(
        runs_on("work"),
        [
            (variable(), second.to_owned()),
            ("CLAUDE_CODE_ENTRYPOINT".to_owned(), String::new())
        ]
    );
    assert_eq!(runs_on("sign-in"), []);
    std::env::remove_var("CLAUDE_CODE_ENTRYPOINT");

    // One goes with its key; the other stays.
    let left = agents::remove_connection("claude", "work").expect("removed");
    assert_eq!(entry_in(&left, "work"), None);
    assert_eq!(entry_in(&left, "api-key").as_deref(), Some("added"));
    let back = agents::put_connection("claude", "work", &settings("Client")).expect("added again");
    assert!(agents::environment_for("claude", Some("work")).is_err());
    assert_eq!(entry_in(&back, "work").as_deref(), Some("added"));
}

#[test]
fn what_a_try_said_of_a_key_stands_until_the_connection_changes() {
    let computer = Computer::new("entries-tried");
    computer.install_all();
    let settings = |label: &str, environment: Value| json!({ "label": label, "keyVariable": "ANTHROPIC_API_KEY", "environment": environment });
    let mut body = settings("Work", json!({}));
    body["key"] = json!("sk-ant-some-secret");
    agents::put_connection("claude", "work", &body).expect("added");
    computer.cli(
        "claude",
        &[
            ("--version", "echo '2.1.3 (Claude Code)'"),
            ("auth", r#"echo '{"loggedIn": true}'"#),
            ("-p", "echo 'Invalid API key'; exit 1"),
        ],
    );
    let answer = |agent: &Value, id: &str| {
        agent["connections"]
            .as_array()
            .and_then(|all| all.iter().find(|c| c["id"] == json!(id)))
            .map(|c| c["lastTry"]["answer"].clone())
            .expect("it is there")
    };
    let tried = agents::try_agent("claude", &json!({ "connection": "work" })).expect("tried");
    assert_eq!(answer(&tried, "work"), json!("signed-out"));
    assert_eq!(answer(&tried, "sign-in"), Value::Null);
    let renamed = agents::put_connection("claude", "work", &settings("Client", json!({})));
    assert_eq!(
        answer(&renamed.expect("renamed"), "work"),
        json!("signed-out")
    );
    let elsewhere = json!({ "ANTHROPIC_BASE_URL": "https://example.test" });
    let moved = agents::put_connection("claude", "work", &settings("Client", elsewhere));
    assert_eq!(answer(&moved.expect("moved"), "work"), Value::Null);
}

#[test]
fn a_key_saved_before_entries_were_kept_is_one_and_stays_when_the_key_goes() {
    let computer = Computer::new("entries-earlier-key");
    computer.install_all();
    nightshift_application::system::keychain::save("claude", "sk-ant-earlier-secret")
        .expect("saved");
    let found = agents::agent("claude").expect("read");
    assert_eq!(entry_in(&found, "api-key").as_deref(), Some("added"));
    assert_eq!(found["defaultConnection"], json!("api-key"));
    let without = agents::remove_key("claude", "api-key").expect("the key goes");
    assert_eq!(entry_in(&without, "api-key").as_deref(), Some("added"));
    let gone = agents::remove_connection("claude", "api-key").expect("removed");
    assert_eq!(entry_in(&gone, "api-key").as_deref(), Some("absent"));
}

use nightshift_domain::skill::SkillRef;

/// A planning conversation on `host` with one skill of the person's own to choose.
fn planning_on(host: &str, computer: &Computer) -> (Arc<Chat>, Arc<Characters>, String, SkillRef) {
    let (chat, _councils, characters, skills) = skills_on(computer);
    skills
        .create(&json!({ "key": "ask-first", "description": "Ask before planning.", "instructions": "Ask one question." }))
        .expect("it is made");
    let project = project_with_a_run(computer);
    let seat = Seat::parse(host).expect("a seat");
    let id = chat
        .start(&seat, Purpose::Plan, Some(project))
        .expect("it starts")
        .id;
    (chat, characters, id, skill_ref("personal", "ask-first"))
}

#[test]
fn a_chosen_skill_goes_whole_with_the_next_message_once_and_so_does_taking_it_off() {
    let computer = Computer::new("chosen-skills");
    computer.install_all();
    let (chat, _characters, id, ask) = planning_on("probe-two", &computer);
    let shown = chat
        .choose_skills(&id, vec![ask.clone(), ask.clone()])
        .expect("it is chosen")
        .to_json();
    assert_eq!(shown["skills"], json!([ask.to_json()]));
    chat.send(&id, "a sync button").expect("it is sent");
    chat.send(&id, "for notes").expect("it is sent");
    chat.choose_skills(&id, Vec::new()).expect("taken off");
    chat.send(&id, "go on").expect("it is sent");
    let told: Vec<String> = received(&id).into_iter().map(|(_, text)| text).collect();
    assert!(told[0].contains("Ask one question."), "{}", told[0]);
    assert!(told[0].ends_with("\n\na sync button"), "{}", told[0]);
    assert_eq!(told[1], "for notes");
    assert!(
        told[2].contains("follow them no more: ask-first."),
        "{}",
        told[2]
    );
    let recorded: Vec<Value> = kept_of(&chat, &id, "skills")
        .iter()
        .map(|e| e["skills"].clone())
        .collect();
    assert_eq!(recorded, [json!([ask.to_json()]), json!([])]);
    // The agent may read the skill's other files where the skill is.
    let launches = PROBE_LAUNCHES.lock().unwrap();
    let folders = &launches.last().expect("it was started").read_dirs;
    assert!(folders.iter().any(|f| f.ends_with("skills/ask-first")));
}

#[test]
fn a_skill_no_source_offers_is_refused_and_one_that_is_gone_later_stays_untold() {
    let computer = Computer::new("chosen-gone");
    computer.install_all();
    let (chat, _characters, id, ask) = planning_on("probe-host", &computer);
    let refused = chat.choose_skills(&id, vec![skill_ref("personal", "nowhere")]);
    assert!(matches!(refused, Err(ChatError::Invalid(why)) if why.contains("personal/ask-first")));
    chat.choose_skills(&id, vec![ask.clone()]).expect("chosen");
    std::fs::remove_dir_all(computer.root.join("app/skills/ask-first")).expect("it is gone");
    chat.send(&id, "hello").expect("it is sent all the same");
    assert_eq!(received(&id), [("send", "hello".to_owned())]);
    // It is kept beside a new choice until the person takes it off.
    let kept = chat.choose_skills(&id, vec![ask.clone()]).expect("kept");
    assert_eq!(kept.skills, [ask]);
}

#[test]
fn a_rewound_conversation_keeps_the_skills_of_the_one_it_came_from() {
    let computer = Computer::new("chosen-rewind");
    computer.install_all();
    let (chat, _characters, id, ask) = planning_on("probe-host", &computer);
    chat.choose_skills(&id, vec![ask.clone()]).expect("chosen");
    exchange(&chat, &id, "one", "fine", None);
    exchange(&chat, &id, "two", "fine", None);
    let second = said(&chat, &id)
        .into_iter()
        .find(|(_, _, text)| text == "two")
        .expect("the second message")
        .0;
    let (new, _) = chat.rewind(&id, second, "two, better").expect("it rewinds");
    assert_eq!(new.skills, [ask]);
    // Its agent starts without a memory of the first one, so it is given the skill again.
    assert!(received(&new.id)[0].1.contains("Ask one question."));
}

/// The keys of the skills an answer found, each with the host whose folder it was in.
fn found_in(answer: &Value) -> Vec<(String, Value)> {
    let found = answer["found"].as_array().expect("a list");
    found
        .iter()
        .map(|f| {
            (
                f["key"].as_str().expect("a key").to_owned(),
                f["host"].clone(),
            )
        })
        .collect()
}

#[test]
fn skills_the_agents_keep_are_found_in_their_newest_version_without_the_parts_of_a_tool() {
    let computer = Computer::new("skills-found");
    computer.install_all();
    let (_chat, _councils, _characters, skills) = skills_on(&computer);
    let probe = computer.home().join(".probe");
    skill_package(&probe.join("skills/pdf"), "pdf", "Fill PDF forms.");
    let version = |v: &str| probe.join(format!("plugins/cache/market/powers/{v}/skills/ideas"));
    skill_package(&version("1.0.0"), "ideas", "The old way.");
    skill_package(&version("2.0.0"), "ideas", "The new way.");
    let old = std::fs::File::open(version("1.0.0").join("SKILL.md")).expect("it opens");
    old.set_modified(std::time::SystemTime::UNIX_EPOCH)
        .expect("it is older");
    let part = probe.join("plugins/cache/market/tool/1/skills/inner");
    skill_package(&part, "inner", "A part.");
    std::fs::write(
        part.join("SKILL.md"),
        "---\nname: inner\ndescription: A part.\nmetadata:\n  internal: true\n---\n",
    )
    .expect("it is written");
    let answer = skills.found(None).expect("they are found");
    let host = json!(PROBE);
    assert_eq!(
        found_in(&answer),
        [("pdf".to_owned(), host.clone()), ("ideas".to_owned(), host)]
    );
    assert_eq!(answer["found"][1]["description"], "The new way.");
    assert_eq!(answer["found"][0]["taken"], false);
    // A folder the person names is shown whole.
    let named = skills
        .found(Some(&probe.join("plugins").to_string_lossy()))
        .expect("it is looked through");
    assert_eq!(found_in(&named).len(), 3);
    assert_eq!(named["found"][0]["host"], Value::Null);
    assert!(
        matches!(skills.found(Some("skills")), Err(SkillError::Invalid(why)) if why.contains("not a full path"))
    );
}

#[test]
fn an_imported_skill_is_a_copy_of_the_persons_own_that_leaves_out_what_is_not_the_skills() {
    let computer = Computer::new("skills-imported");
    computer.install_all();
    let (_chat, _councils, _characters, skills) = skills_on(&computer);
    let from = computer.root.join("downloads/pdf");
    skill_package(&from, "pdf", "Fill PDF forms.");
    std::fs::create_dir_all(from.join("node_modules/x")).expect("made");
    std::fs::write(computer.root.join("secret.txt"), "no").expect("written");
    std::os::unix::fs::symlink(computer.root.join("secret.txt"), from.join("out.txt"))
        .expect("linked");
    let folder = from.to_string_lossy().into_owned();
    let made = skills
        .import(&json!({ "folder": folder }))
        .expect("imported");
    assert_eq!(made["skill"]["source"], "personal");
    assert_eq!(made["skill"]["origin"], Value::Null);
    let mut left_out: Vec<&str> = made["leftOut"]
        .as_array()
        .expect("a list")
        .iter()
        .filter_map(Value::as_str)
        .collect();
    left_out.sort_unstable();
    assert_eq!(left_out, ["node_modules", "out.txt"]);
    let copy = std::path::PathBuf::from(made["skill"]["folder"].as_str().expect("a folder"));
    assert_eq!(
        std::fs::read_to_string(copy.join("forms.md")).expect("copied"),
        "Fill every field.\n"
    );
    assert!(!copy.join("out.txt").exists() && !copy.join("node_modules").exists());

    // A name that is taken needs another, and nothing is left behind of a refused import.
    assert!(
        matches!(skills.import(&json!({ "folder": folder })), Err(SkillError::NameNeeded(why)) if why.contains("already have a skill called pdf"))
    );
    let again = skills
        .import(&json!({ "folder": folder, "as": "my-pdf" }))
        .expect("under another name");
    assert_eq!(again["skill"]["key"], "my-pdf");
    assert_eq!(
        skills.found(Some(&folder)).expect("found")["found"][0]["taken"],
        true
    );
    let text = "---\nname: ideas\ndescription: Ask first.\n---\n\nAsk.\n";
    let typed = skills
        .import(&json!({ "text": text }))
        .expect("from its text");
    assert_eq!(typed["skill"]["instructions"], "Ask.");
    for wrong in [
        json!({}),
        json!({ "folder": folder, "text": text }),
        json!({ "text": "no header" }),
        json!({ "folder": computer.root.to_string_lossy() }),
        json!({ "text": text, "as": "../up" }),
        json!({ "folder": folder, "as": "Not A Key" }),
    ] {
        assert!(skills.import(&wrong).is_err(), "{wrong}");
    }
    assert!(matches!(
        skills.import(&json!({ "text": "no header" })),
        Err(SkillError::NotASkill(_))
    ));
    let own = skills.list().expect("listed")["skills"]
        .as_array()
        .expect("a list")
        .len();
    assert_eq!(own, 3);
}
