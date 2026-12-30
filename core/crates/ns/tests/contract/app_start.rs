//! The app runs each verb through the plugin copy of the agent it is for, whichever agent's copy
//! opened the app: a started shift has its watchman, and its stop and messages reach it.

#![cfg(unix)]

use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::support::{copy_tree, end_all_in, plugin_root, symlink, system_path, Fixture};

const TEMPLATE: &str =
    include_str!("../../../../../plugins/nightshift/config/nightshift-rules-template.json");
const PLAN: &str = "# Punch List — Night Work\n\n## Shift contract\n\nWork it.\n\n## Items\n\n- [ ] **1. One.** <!-- id: aa11 -->\n";
/// An agent's CLI: it answers every probe at once, and a worker stays at work.
const AGENT: &str =
    "#!/bin/sh\ncase \"$*\" in *' -p'*|exec*) env > \"$HOME/worker-env\"; exec sleep 60 ;; agents*) echo '[]' ;; esac\n";
pub(crate) const CODEX_COPY: &str = ".codex/plugins/cache/nightshift/nightshift/9.9.9";
pub(crate) const CLAUDE_COPY: &str = ".claude/plugins/cache/nightshift/nightshift/9.9.9";
pub(crate) const SHIFT: &str = "shifts/night-work";

/// A person's home with the plugin copies named, and a project that holds one waiting plan.
pub(crate) struct Person {
    pub(crate) f: Fixture,
    pub(crate) home: PathBuf,
}

impl Person {
    pub(crate) fn new(name: &str, copies: &[&str]) -> Self {
        let f = Fixture::new(name);
        f.file("state-version", "5\n");
        f.file("rules.json", TEMPLATE);
        f.file("plans/night-work/punch-list.md", PLAN);
        f.file("runtime/work-mode", "artifact\n");
        let home = f.project.join("home");
        for copy in copies {
            let copy = home.join(copy);
            copy_tree(&plugin_root(), &copy, &|_| false);
            std::fs::create_dir_all(copy.join("bin")).expect("the core's folder");
            symlink(Path::new(env!("CARGO_BIN_EXE_ns")), &copy.join("bin/ns"));
        }
        if copies.contains(&CLAUDE_COPY) {
            crate::support::write_record(
                home.join(".claude/plugins/installed_plugins.json"),
                json!({ "plugins": { "nightshift@nightshift": [{ "installPath": home.join(CLAUDE_COPY) }] } })
                    .to_string(),
            )
            .expect("Claude Code's record");
        }
        if copies.contains(&CODEX_COPY) {
            crate::support::write_record(
                home.join(".codex/config.toml"),
                "[plugins.\"nightshift@nightshift\"]\nenabled = true\n",
            )
            .expect("Codex's record");
        }
        let config = home.join("config/nightshift");
        std::fs::create_dir_all(&config).expect("the config folder");
        crate::support::write_record(
            config.join("projects.md"),
            format!("{}\n", f.project.display()),
        )
        .expect("the project list");
        let bin = home.join("cli");
        std::fs::create_dir_all(&bin).expect("the CLI folder");
        for cli in ["claude", "codex"] {
            crate::support::fake_program(&bin, cli, &[]);
            crate::support::write_record(bin.join(cli), AGENT).expect("the CLI");
        }
        Self { f, home }
    }

    pub(crate) fn state(&self, rel: &str) -> PathBuf {
        self.f.project.join(".nightshift").join(rel)
    }

    pub(crate) fn text(&self, rel: &str) -> String {
        crate::support::read_record(self.state(rel)).unwrap_or_default()
    }

    /// The live watchman's pid, as the shift's own record names it.
    pub(crate) fn watchman(&self) -> Option<String> {
        let pid = self
            .text(&format!("{SHIFT}/runtime/.watchman"))
            .lines()
            .next()?
            .to_owned();
        (nightshift_application::system::process::pid_alive(&pid)
            == nightshift_application::system::process::Alive::Yes)
            .then_some(pid)
    }
}

impl Drop for Person {
    fn drop(&mut self) {
        let worker = self
            .text(&format!("{SHIFT}/runtime/.shift-lease"))
            .lines()
            .nth(4)
            .and_then(|pid| pid.parse::<u32>().ok());
        if let Some(pid) = worker {
            let _ = nightshift_application::system::process::end_group(
                pid,
                nightshift_application::system::process::Signal::Kill,
            );
        }
        if let Some(pid) = self.watchman().and_then(|pid| pid.parse().ok()) {
            let _ = nightshift_application::system::process::signal(
                pid,
                nightshift_application::system::process::Signal::Kill,
            );
        }
        // Whatever is left of them writes in the folder that goes next.
        end_all_in(&self.f.project);
    }
}

/// The app, opened from the plugin copy `copy`.
pub(crate) struct App {
    child: Child,
    port: u16,
    key: String,
}

impl App {
    pub(crate) fn opened_from(person: &Person, copy: &str) -> Self {
        Self::opened_with(person, copy, &[])
    }

    /// [`App::opened_from`] with more in its environment, which what it starts gets too.
    pub(crate) fn opened_with(person: &Person, copy: &str, env: &[(&str, &str)]) -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_ns"))
            .args(["ui", "--isolated", "--port", "0", "--no-open"])
            .env_clear()
            .env("PATH", system_path(&person.home.join("cli")))
            .env("HOME", &person.home)
            .env("XDG_CONFIG_HOME", person.home.join("config"))
            .env("XDG_DATA_HOME", person.home.join("data"))
            .env("NIGHTSHIFT_KEYCHAIN", "memory")
            .env("NIGHTSHIFT_UPDATES_INDEX", "file:///nowhere/{package}")
            .env("NIGHTSHIFT_UI_MIRROR", "file:///nowhere/{version}")
            .env("NIGHTSHIFT_PLUGIN_ROOT", person.home.join(copy))
            .envs(env.iter().copied())
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("the app starts");
        let mut lines = BufReader::new(child.stdout.take().expect("its output")).lines();
        // The line for agents names the app's address, then its key.
        let said = lines
            .by_ref()
            .map_while(Result::ok)
            .find(|l| l.contains("x-nightshift-key: "))
            .expect("the app prints its key");
        std::thread::spawn(move || lines.map_while(Result::ok).for_each(drop));
        let after = |mark: &str| said.split_once(mark).expect("a mark").1;
        let key = after("x-nightshift-key: ").to_owned();
        let port = after("http://127.0.0.1:")
            .split('/')
            .next()
            .and_then(|p| p.parse().ok())
            .expect("a port");
        Self { child, port, key }
    }

    pub(crate) fn call(&self, method: &str, path: &str, body: &Value) -> (u16, Value) {
        let mut stream = TcpStream::connect(("127.0.0.1", self.port)).expect("the app answers");
        let body = body.to_string();
        write!(
            stream,
            "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nx-nightshift-key: {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            self.port, self.key, body.len()
        )
        .expect("the request is sent");
        let mut answer = String::new();
        stream.read_to_string(&mut answer).expect("the answer");
        let (head, body) = answer.split_once("\r\n\r\n").expect("a head and a body");
        let status = head
            .split(' ')
            .nth(1)
            .and_then(|s| s.parse().ok())
            .expect("a status");
        let from = body.find('{').unwrap_or(0);
        let to = body.rfind('}').map_or(body.len(), |at| at + 1);
        (
            status,
            serde_json::from_str(&body[from..to]).unwrap_or(Value::Null),
        )
    }

    /// The path of the one project's shifts.
    pub(crate) fn shifts(&self) -> String {
        let (_, listed) = self.call("GET", "/api/projects", &Value::Null);
        let id = listed["projects"][0]["id"].as_str().expect("the project");
        format!("/api/projects/{id}/shifts")
    }

    pub(crate) fn start(&self, host: &str) -> (u16, Value) {
        self.call(
            "POST",
            &self.shifts(),
            &json!({ "plan": "night-work", "host": host, "background": true }),
        )
    }
}

impl Drop for App {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

pub(crate) fn until(what: &str, holds: impl Fn() -> bool) {
    let end = Instant::now() + Duration::from_secs(20);
    while !holds() {
        assert!(Instant::now() < end, "{what}");
        std::thread::sleep(Duration::from_millis(100));
    }
}

#[test]
fn a_shift_started_on_another_agent_than_the_apps_has_its_own_watchman() {
    let person = Person::new("app-other-agent", &[CODEX_COPY, CLAUDE_COPY]);
    // What Codex and Claude Code set in the commands of a conversation that opens the app.
    let marks = [
        ("CODEX_THREAD_ID", "t1"),
        ("CLAUDECODE", "1"),
        ("CLAUDE_CODE_SESSION_ID", "c1"),
    ];
    let app = App::opened_with(&person, CODEX_COPY, &marks);
    let (status, answer) = app.start("claude");
    let output = person.text(&format!("{SHIFT}/runtime/watchman.log"));
    assert_eq!(status, 200, "{answer}");
    assert!(
        person.watchman().is_some(),
        "no watchman watches the shift: {output}"
    );
    // The worker may hand an item to another agent, whose commands must not run as this one's.
    let env = crate::support::read_record(person.home.join("worker-env")).expect("the worker ran");
    assert!(!env.contains("NIGHTSHIFT_HOST="), "{env}");
    // Nor do they run as commands of the conversation the app was opened from.
    for (mark, _) in marks {
        assert!(!env.contains(&format!("{mark}=")), "{env}");
    }

    let shift = format!("{}/night-work", app.shifts());
    let (status, answer) = app.call(
        "POST",
        &format!("{shift}/messages"),
        &json!({ "text": "Keep the old names." }),
    );
    assert_eq!(status, 200, "{answer}");
    assert!(person
        .text(&format!("{SHIFT}/inbox/messages.md"))
        .contains("Keep the old names."));
    // A shift is stopped even after its agent's copy is uninstalled.
    std::fs::remove_file(person.home.join(".claude/plugins/installed_plugins.json"))
        .expect("the copy goes");
    let (status, answer) = app.call("POST", &format!("{shift}/stop"), &json!({}));
    assert_eq!(status, 200, "{answer}");
    assert!(person.state(&format!("{SHIFT}/STOP")).is_file());
    until("the watchman outlived the stop", || {
        person.watchman().is_none()
    });
}

#[test]
fn a_background_start_says_when_the_agent_holds_the_hooks_back() {
    let trusted = "\n[hooks.state.\"nightshift@nightshift:hooks/codex/hooks.json:stop:0:0\"]\ntrusted_hash = \"x\"\n";
    for (name, record, warned) in [
        ("start-hooks-held", "", true),
        ("start-hooks-trusted", trusted, false),
    ] {
        let person = Person::new(name, &[CODEX_COPY]);
        let config = person.home.join(".codex/config.toml");
        let enabled = crate::support::read_record(&config).expect("Codex's record");
        crate::support::write_record(&config, enabled + record).expect("what the person trusted");
        let out = Command::new(env!("CARGO_BIN_EXE_ns"))
            .args(["start-shift", "--plan", "night-work"])
            .args(["--host", "codex", "--background"])
            .current_dir(&person.f.project)
            .env_clear()
            .env("PATH", system_path(&person.home.join("cli")))
            .env("HOME", &person.home)
            .env("XDG_CONFIG_HOME", person.home.join("config"))
            .env("XDG_DATA_HOME", person.home.join("data"))
            .env("NIGHTSHIFT_PLUGIN_ROOT", person.home.join(CODEX_COPY))
            .stdin(Stdio::null())
            .output()
            .expect("ns runs");
        let said = String::from_utf8_lossy(&out.stdout);
        assert!(out.status.success(), "{said}");
        let told = said
            .lines()
            .any(|l| l.starts_with("warn hooks ") && l.contains("trust Nightshift hooks"));
        assert_eq!(told, warned, "{said}");
    }
}

#[test]
fn a_start_on_an_agent_with_no_copy_is_refused_before_the_plan_moves() {
    let person = Person::new("app-no-copy", &[CODEX_COPY]);
    let app = App::opened_from(&person, CODEX_COPY);
    let (status, answer) = app.start("claude");
    assert_eq!(status, 409, "{answer}");
    let why = answer["detail"].as_str().unwrap_or_default();
    assert!(
        why.contains("not installed in Claude Code") && why.contains("Codex"),
        "{answer}"
    );
    assert!(crate::support::has_record(
        person.state("plans/night-work/punch-list.md")
    ));
    assert!(!person.state(SHIFT).exists());
}

#[test]
fn a_start_whose_watchman_did_not_arm_says_why_and_can_try_again() {
    let person = Person::new("app-unwatched", &[CLAUDE_COPY]);
    // The watchman has nowhere to write, so it cannot start.
    let blocked = person.state("plans/night-work/runtime/watchman.log");
    std::fs::create_dir_all(&blocked).expect("a folder in the log's place");
    let app = App::opened_from(&person, CLAUDE_COPY);
    let (status, answer) = app.start("claude");
    assert_eq!(status, 200, "{answer}");
    let names_the_log = |why: &Value, words: &Value| {
        let holds = |said: &Value, part: &str| said.as_str().is_some_and(|s| s.contains(part));
        holds(why, "watchman.log was not written")
            && words["key"] == "watchNotWritten"
            && holds(&words["values"]["path"], "watchman.log")
    };
    let why = &answer["unwatched"];
    assert!(names_the_log(&why["reason"], &why["words"]), "{answer}");

    let watch = format!("{}/night-work/watchman", app.shifts());
    let (status, answer) = app.call("POST", &watch, &json!({}));
    assert_eq!(status, 409, "{answer}");
    assert!(
        names_the_log(&answer["detail"], &answer["words"]),
        "{answer}"
    );

    std::fs::remove_dir(person.state(&format!("{SHIFT}/runtime/watchman.log")))
        .expect("the log's place is free");
    let (status, answer) = app.call("POST", &watch, &json!({}));
    assert_eq!(status, 200, "{answer}");
    let watchman = person.watchman();
    assert!(watchman.is_some());
    // Asked again, it keeps the one at work.
    assert_eq!(app.call("POST", &watch, &json!({})).0, 200);
    assert_eq!(person.watchman(), watchman);

    let shift = watch.trim_end_matches("/watchman");
    assert_eq!(
        app.call("POST", &format!("{shift}/stop"), &json!({})).0,
        200
    );
    let (status, answer) = app.call("POST", &watch, &json!({}));
    assert_eq!(status, 409, "a stopped shift is never watched: {answer}");
    assert!(person.watchman().is_none());
}

#[test]
fn a_name_that_nothing_has_is_answered_with_the_names_there_are() {
    let person = Person::new("app-misspelled", &[CLAUDE_COPY]);
    let app = App::opened_from(&person, CLAUDE_COPY);
    let project = app.shifts().trim_end_matches("/shifts").to_owned();
    for (path, there) in [
        (format!("{project}/plans/nite-work"), "night-work"),
        (
            format!("{project}x/plans/night-work"),
            &project["/api/projects/".len()..],
        ),
    ] {
        let (status, answer) = app.call("GET", &path, &Value::Null);
        assert_eq!(status, 404, "{answer}");
        let why = answer["detail"].as_str().unwrap_or_default();
        assert!(why.contains(there), "{path}: {answer}");
    }
}

#[test]
fn a_shift_the_owner_runs_without_a_watchman_is_not_reported_as_unwatched() {
    let person = Person::new("app-watch-off", &[CLAUDE_COPY]);
    let mut rules: Value = serde_json::from_str(TEMPLATE).expect("the template");
    rules["watchMinutes"] = json!(0);
    person.f.file("rules.json", &rules.to_string());
    let app = App::opened_from(&person, CLAUDE_COPY);
    let (status, answer) = app.start("claude");
    assert_eq!(status, 200, "{answer}");
    assert_eq!(answer["unwatched"], Value::Null, "{answer}");
    assert!(person.watchman().is_none());
}

#[test]
fn what_a_person_writes_in_the_app_never_stands_among_a_programs_arguments() {
    let p = Person::new("app-private", &[CLAUDE_COPY]);
    // The copy's core, which keeps what it is started with.
    let core = p.home.join(CLAUDE_COPY).join("bin/ns");
    let seen = p.home.join("arguments");
    std::fs::remove_file(&core).expect("the link goes");
    crate::support::fake_program(core.parent().expect("a folder"), "ns", &[]);
    crate::support::write_record(
        &core,
        format!(
            "#!/bin/sh\nprintf '%s\\n' \"$*\" >>'{}'\nexec '{}' \"$@\"\n",
            seen.display(),
            env!("CARGO_BIN_EXE_ns")
        ),
    )
    .expect("the core");
    let app = App::opened_from(&p, CLAUDE_COPY);
    let (status, said) = app.call(
        "POST",
        "/api/schedules",
        &json!({ "target": { "scope": "person" }, "fields": {
            "name": "Morning check", "cadence": "daily", "time": "07:30",
            "prompt": "PRIVATE ask about\nthe merger", "context": "PRIVATE context" } }),
    );
    assert_eq!(status, 201, "{said}");
    let file = said["schedules"][0]["file"].as_str().expect("its record");
    let kept = crate::support::read_record(file).expect("the record");
    assert!(
        kept.contains("PRIVATE ask about\nthe merger") && kept.contains("PRIVATE context"),
        "{kept}"
    );
    let arguments = crate::support::read_record(&seen).expect("it ran");
    assert!(arguments.contains("dispatch"), "{arguments}");
    assert!(!arguments.contains("PRIVATE"), "{arguments}");
}
