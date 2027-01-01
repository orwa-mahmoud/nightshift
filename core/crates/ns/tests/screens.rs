//! `ns ui` and the app's screens: among the versions in the per-user store and the screens beside
//! the core, the running app serves the newest one built for its contract and says so.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{channel, Receiver};
use std::time::{Duration, Instant};

/// The header a call of the app itself carries.
const KEY: &str = "x-nightshift-key";
const START_TIMEOUT: Duration = Duration::from_secs(20);

/// A person's folders and a plugin copy, empty, under a folder of their own.
struct Home {
    root: PathBuf,
}

impl Home {
    fn new(name: &str) -> Self {
        let root =
            std::env::temp_dir().join(format!("nightshift-ui-{name}-{}", std::process::id()));
        if root.exists() {
            std::fs::remove_dir_all(&root).unwrap();
        }
        std::fs::create_dir_all(root.join("plugin/runtime")).unwrap();
        std::fs::write(root.join("plugin/runtime/ui-locations"), "ui/dist\n").unwrap();
        Self { root }
    }

    fn store(&self) -> PathBuf {
        self.root.join("data/nightshift/ui")
    }

    fn shipped(&self) -> PathBuf {
        self.root.join("plugin/ui/dist")
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut all = vec!["ui"];
        all.extend_from_slice(args);
        let mut command = self.ns(&all);
        command.stdin(Stdio::null()).stderr(Stdio::piped());
        command
    }

    /// `ns` with `args`, for the person this home is of.
    fn ns(&self, args: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_ns"));
        command
            .args(args)
            .env_remove("CLAUDE_PROJECT_DIR")
            .env_remove("NIGHTSHIFT_APP_UI_ROOT")
            .env("NIGHTSHIFT_PLUGIN_ROOT", self.root.join("plugin"))
            .env("HOME", &self.root)
            .env("USERPROFILE", &self.root)
            .env("XDG_DATA_HOME", self.root.join("data"))
            .env("LOCALAPPDATA", self.root.join("data"))
            .env("XDG_CONFIG_HOME", self.root.join("config"))
            .env("APPDATA", self.root.join("config"));
        command
    }

    /// This core's contract digest, as `ns ui --list-screens` states it.
    fn contract(&self) -> String {
        let out = self.command(&["--list-screens"]).output().unwrap();
        let text = String::from_utf8(out.stdout).unwrap();
        let first = text.lines().next().unwrap_or_default();
        first
            .rsplit_once("contract ")
            .unwrap_or_else(|| panic!("no contract in: {text}"))
            .1
            .to_owned()
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

/// Screens at `root` whose page says `version`.
fn install(root: &Path, version: &str, contract: &str) {
    std::fs::create_dir_all(root).unwrap();
    std::fs::write(
        root.join("index.html"),
        format!("<title>screens {version}</title>"),
    )
    .unwrap();
    std::fs::write(
        root.join("manifest.json"),
        format!(r#"{{"version":"{version}","contract":"{contract}"}}"#),
    )
    .unwrap();
}

/// A running app: what it printed up to the end of its start, and its port.
struct App {
    child: Child,
    port: u16,
    printed: String,
}

impl App {
    fn start(home: &Home, args: &[&str]) -> Self {
        Self::start_with(home, args, &[])
    }

    fn start_with(home: &Home, args: &[&str], env: &[(&str, &str)]) -> Self {
        let mut all = vec!["--isolated", "--port", "0", "--no-open"];
        all.extend_from_slice(args);
        let mut child = home
            .command(&all)
            .envs(env.iter().copied())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let lines = lines_of(child.stdout.take().unwrap());
        let (mut printed, deadline) = (String::new(), Instant::now() + START_TIMEOUT);
        // The start's last line is about the plugin, which this home has none of.
        while !printed.contains("The Nightshift plugin is not installed yet") {
            let left = deadline.saturating_duration_since(Instant::now());
            match lines.recv_timeout(left) {
                Ok(line) => {
                    printed.push_str(&line);
                    printed.push('\n');
                }
                Err(e) => {
                    let _ = child.kill();
                    panic!("ns ui did not finish its start ({e}); it printed:\n{printed}");
                }
            }
        }
        let port = printed
            .lines()
            .find_map(|l| l.strip_prefix("Nightshift is running at http://127.0.0.1:"))
            .and_then(|p| p.trim().parse().ok())
            .unwrap_or_else(|| panic!("no address in:\n{printed}"));
        Self {
            child,
            port,
            printed,
        }
    }

    /// The body the app answers a browser opening `path` with.
    fn page(&self, path: &str) -> String {
        let mut stream = TcpStream::connect(("127.0.0.1", self.port)).unwrap();
        write!(
            stream,
            "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nSec-Fetch-Mode: navigate\r\nSec-Fetch-Dest: document\r\nConnection: close\r\n\r\n",
            self.port
        )
        .unwrap();
        let mut answer = String::new();
        stream.read_to_string(&mut answer).unwrap();
        let Some((_, body)) = answer.split_once("\r\n\r\n") else {
            panic!("no body in: {answer}");
        };
        body.to_owned()
    }
}

impl App {
    /// The JSON the app answers one of its own calls with.
    fn call(&self, method: &str, path: &str) -> serde_json::Value {
        self.send(method, path, "")
    }

    fn send(&self, method: &str, path: &str, sent: &str) -> serde_json::Value {
        let key = self
            .printed
            .lines()
            .find_map(|l| l.split_once(&format!("{KEY}: ")))
            .unwrap_or_else(|| panic!("no key in:\n{}", self.printed))
            .1
            .trim();
        let mut stream = TcpStream::connect(("127.0.0.1", self.port)).unwrap();
        write!(
            stream,
            "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\n{KEY}: {key}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{sent}",
            self.port,
            sent.len()
        )
        .unwrap();
        let mut answer = String::new();
        stream.read_to_string(&mut answer).unwrap();
        let body = answer.split_once("\r\n\r\n").unwrap().1;
        serde_json::from_str(body).unwrap_or_else(|e| panic!("{e} in: {answer}"))
    }
}

impl Drop for App {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn lines_of(out: impl Read + Send + 'static) -> Receiver<String> {
    let (send, receive) = channel();
    std::thread::spawn(move || {
        for line in BufReader::new(out).lines().map_while(Result::ok) {
            if send.send(line).is_err() {
                break;
            }
        }
    });
    receive
}

#[test]
fn the_newest_screens_built_for_the_core_are_served_and_newer_ones_for_another_are_named() {
    let home = Home::new("newest");
    let ours = home.contract();
    install(&home.store().join("0.9.0"), "0.9.0", &ours);
    install(&home.store().join("0.10.0"), "0.10.0", &ours);
    install(&home.store().join("0.11.0"), "0.11.0", "another");
    install(&home.shipped(), "0.2.0", &ours);

    let app = App::start(&home, &[]);
    assert!(
        app.printed
            .contains("Serving the app's screens 0.10.0 from"),
        "{}",
        app.printed
    );
    let skipped = app
        .printed
        .lines()
        .find(|l| l.starts_with("Screens 0.11.0 at"))
        .unwrap_or_else(|| panic!("0.11.0 is not named in:\n{}", app.printed));
    assert!(skipped.contains("built for another core"), "{skipped}");
    assert!(skipped.contains("install-ui --version"), "{skipped}");
    assert!(!app.printed.contains("Screens 0.9.0 at"), "{}", app.printed);
    assert_eq!(app.page("/"), "<title>screens 0.10.0</title>");
    assert_eq!(app.page("/runs/any"), "<title>screens 0.10.0</title>");
}

#[test]
fn a_named_or_pinned_version_is_served_over_the_newest() {
    let home = Home::new("pinned");
    let ours = home.contract();
    install(&home.store().join("0.9.0"), "0.9.0", &ours);
    install(&home.store().join("0.10.0"), "0.10.0", &ours);
    install(&home.store().join("0.8.0"), "0.8.0", "another");

    let named = App::start(&home, &["--screens", "0.9.0"]);
    assert_eq!(named.page("/"), "<title>screens 0.9.0</title>");
    drop(named);

    std::fs::write(home.store().join("pinned"), "0.8.0\n").unwrap();
    let pinned = App::start(&home, &[]);
    assert!(
        pinned.printed.contains("were built for another core"),
        "{}",
        pinned.printed
    );
    assert_eq!(pinned.page("/"), "<title>screens 0.8.0</title>");
    drop(pinned);

    let out = home
        .command(&["--port", "0", "--no-open", "--screens", "7.7.7"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(
        said.contains("7.7.7") && said.contains("install-ui --version 7.7.7"),
        "{said}"
    );
}

#[test]
fn screens_for_another_core_fall_back_to_the_ones_beside_the_core() {
    let home = Home::new("fallback");
    let ours = home.contract();
    install(&home.store().join("0.11.0"), "0.11.0", "another");
    install(&home.shipped(), "0.2.0", &ours);
    let app = App::start(&home, &[]);
    assert!(
        app.printed.contains("Serving the app's screens 0.2.0 from"),
        "{}",
        app.printed
    );
    assert_eq!(app.page("/"), "<title>screens 0.2.0</title>");
    drop(app);

    install(&home.shipped(), "0.2.0", "yet another");
    let unfit = App::start(&home, &[]);
    assert!(
        unfit.printed.contains("were built for another core"),
        "{}",
        unfit.printed
    );
    assert!(
        unfit.printed.contains("Screens 0.11.0 at"),
        "{}",
        unfit.printed
    );
    assert_eq!(unfit.page("/"), "<title>screens 0.2.0</title>");
}

/// npm replaces the screens the launcher names while the app runs on the core it started with.
#[test]
fn screens_replaced_while_the_app_runs_never_meet_a_core_they_were_not_built_for() {
    let home = Home::new("replaced");
    let ours = home.contract();
    let named = home.root.join("node_modules/nightshift-ui/dist");
    install(&named, "0.2.0", &ours);
    let screens = [("NIGHTSHIFT_APP_UI_ROOT", named.to_str().unwrap())];
    let app = App::start_with(&home, &[], &screens);
    assert_eq!(app.page("/"), "<title>screens 0.2.0</title>");

    install(&named, "0.2.1", &ours);
    assert_eq!(app.page("/"), "<title>screens 0.2.1</title>");

    install(&named, "0.3.0", "the next core's");
    let notice = app.page("/projects/any");
    assert!(!notice.contains("screens 0.3.0"), "{notice}");
    assert!(notice.contains("start it again"), "{notice}");

    install(&home.store().join("0.2.0"), "0.2.0", &ours);
    assert_eq!(app.page("/"), "<title>screens 0.2.0</title>");
    drop(app);

    let chosen = App::start_with(&home, &[], &screens);
    assert_eq!(chosen.page("/"), "<title>screens 0.3.0</title>");
}

/// A project with one plan and one shift of the same list: it has no gates, its item no evidence, and
/// that item waits for one the list does not have.
fn project_with_a_bare_plan(home: &Home) -> PathBuf {
    let project = home.root.join("project");
    let records = project.join(".nightshift");
    std::fs::create_dir_all(records.join("runtime")).unwrap();
    for folder in ["plans/later", "shifts/night"] {
        let items = records.join(folder).join("items");
        std::fs::create_dir_all(&items).unwrap();
        std::fs::write(
            items.with_file_name("contract.md"),
            "# Punch List — Later\n",
        )
        .unwrap();
        std::fs::write(
            items.join("01-lamp-aa11.md"),
            "# 1. Lamp.\n\n- [ ] Done <!-- id: aa11 -->\n\n- After item 9.\n",
        )
        .unwrap();
    }
    std::fs::write(records.join("state-version"), "5\n").unwrap();
    std::fs::write(records.join("runtime/work-mode"), "artifact\n").unwrap();
    project
}

#[test]
fn a_plan_warns_as_its_person_chose_unless_its_project_says_otherwise() {
    let home = Home::new("warnings");
    let ours = home.contract();
    install(&home.shipped(), "0.2.0", &ours);
    let project = project_with_a_bare_plan(&home);
    let ns = |args: &[&str]| {
        let out = home
            .ns(args)
            .arg("--project")
            .arg(&project)
            .env("NIGHTSHIFT_SHIFT", "night")
            .output()
            .unwrap();
        String::from_utf8_lossy(&out.stdout).into_owned()
    };
    ns(&["projects", "add"]);
    let app = App::start(&home, &[]);
    let listed = app.call("GET", "/api/projects");
    let id = listed["projects"][0]["id"]
        .as_str()
        .unwrap_or_else(|| panic!("no project in {listed}"))
        .to_owned();

    // Each warning's own setting, what the page calls it, and how the start words it.
    let warnings = [
        ("noGates", "gates", "the plan has no gates"),
        ("noEvidence", "evidence", "what shows the work of item 1"),
    ];
    for (setting, kind, words) in warnings {
        let choose = |on: bool| {
            app.send(
                "PUT",
                "/api/settings",
                &format!(r#"{{"planWarnings":{{"{setting}":{on}}}}}"#),
            )
        };
        for (person, says, wanted) in [
            (false, "person", false),
            (true, "person", true),
            (true, "off", false),
            (false, "on", true),
        ] {
            choose(person);
            std::fs::write(
                project.join(".nightshift/rules.json"),
                format!(r#"{{"planWarnings":{{"{setting}":"{says}"}}}}"#),
            )
            .unwrap();
            let page = app.call("GET", &format!("/api/projects/{id}/plans/later"));
            let shown: Vec<&str> = page["plan"]["lacks"]
                .as_array()
                .unwrap_or_else(|| panic!("no lacks in {page}"))
                .iter()
                .filter_map(|lack| lack["kind"].as_str())
                .collect();
            let start = ns(&["start-preflight", "--host", "claude", "--dry-run"]);
            let case = format!("{setting}: person {person}, project {says}\n{shown:?}\n{start}");
            assert_eq!(shown.contains(&kind), wanted, "{case}");
            assert_eq!(start.contains(words), wanted, "{case}");
            // The other warning is off, and one about a waiting item is no choice.
            assert_eq!(shown.len(), 1 + usize::from(wanted), "{case}");
            assert!(shown.contains(&"missing"), "{case}");
            assert!(
                start.contains("warn plan item 1 waits for item 9"),
                "{case}"
            );
        }
        choose(false);
    }
}

/// Releases of the screens on a mirror made of files, and what the registry says is published.
#[cfg(unix)]
mod published {
    use super::*;

    impl Home {
        fn mirror(&self) -> PathBuf {
            self.root.join("mirror")
        }

        /// The runtime files of the plugin in the checkout, whose installer the app runs, in a copy
        /// that names no screens; a case that wants named screens adds its own.
        fn with_installer(self) -> Self {
            let source =
                Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../plugins/nightshift/runtime");
            for entry in std::fs::read_dir(source).unwrap() {
                let entry = entry.unwrap();
                if entry.path().is_file() {
                    std::fs::copy(
                        entry.path(),
                        self.root.join("plugin/runtime").join(entry.file_name()),
                    )
                    .unwrap();
                }
            }
            let names = self.root.join("plugin/runtime/ui-release.tsv");
            let text = std::fs::read_to_string(&names).unwrap();
            let unnamed: Vec<&str> = text
                .lines()
                .filter(|line| {
                    !["version\t", "contract\t", "sha256\t"]
                        .iter()
                        .any(|row| line.starts_with(row))
                })
                .collect();
            std::fs::write(&names, unnamed.join("\n") + "\n").unwrap();
            self
        }

        /// Publish `version` of the screens; its archive's SHA-256.
        fn publish(&self, version: &str, contract: &str) -> String {
            let built = self.root.join("built").join(version);
            install(&built.join("nightshift-ui"), version, contract);
            let release = self.mirror().join(format!("app-v{version}"));
            std::fs::create_dir_all(&release).unwrap();
            let archive = release.join(format!("nightshift-ui-{version}.tar.gz"));
            let packed = Command::new("tar")
                .env("COPYFILE_DISABLE", "1")
                .arg("-czf")
                .arg(&archive)
                .arg("-C")
                .arg(&built)
                .arg("nightshift-ui")
                .status()
                .unwrap();
            assert!(packed.success());
            let sha = nightshift_domain::digest::sha256_hex(&std::fs::read(&archive).unwrap());
            std::fs::write(
                archive.with_file_name(format!("nightshift-ui-{version}.tar.gz.sha256")),
                format!("{sha}  nightshift-ui-{version}.tar.gz\n"),
            )
            .unwrap();
            sha
        }

        /// The registry's answer: the plugin's newest release, and the newest screens for `contract`.
        fn registry(&self, plugin: &str, screens: &str, contract: &str) {
            std::fs::create_dir_all(self.mirror()).unwrap();
            let write = |package: &str, text: String| {
                std::fs::write(self.mirror().join(package), text).unwrap();
            };
            write("nightshift-agents", format!(r#"{{"latest":"{plugin}"}}"#));
            write(
                "nightshift-ui",
                format!(
                    r#"{{"latest":"9.9.9","contract-{}":"{screens}"}}"#,
                    &contract[..16]
                ),
            );
        }

        /// The app, with every address it looks at on the mirror.
        fn start(&self) -> App {
            let mirror = format!("file://{}", self.mirror().display());
            App::start_with(
                self,
                &[],
                &[
                    (
                        "NIGHTSHIFT_UI_MIRROR",
                        &format!("{mirror}/app-v{{version}}"),
                    ),
                    ("NIGHTSHIFT_UPDATES_INDEX", &format!("{mirror}/{{package}}")),
                ],
            )
        }
    }

    #[test]
    fn an_app_with_no_screens_fetches_the_ones_its_plugin_names() {
        let home = Home::new("names").with_installer();
        let ours = home.contract();
        let sha = home.publish("1.0.0", &ours);
        let names = home.root.join("plugin/runtime/ui-release.tsv");
        let text = std::fs::read_to_string(&names).unwrap();
        std::fs::write(
            &names,
            format!("{text}version\t1.0.0\ncontract\t{ours}\nsha256\t{sha}\n"),
        )
        .unwrap();
        let app = home.start();
        assert_eq!(
            app.page("/"),
            "<title>screens 1.0.0</title>",
            "{}",
            app.printed
        );
    }

    #[test]
    fn an_app_whose_plugin_names_no_fitting_screens_fetches_the_newest_that_fit() {
        let home = Home::new("fits").with_installer();
        let ours = home.contract();
        home.publish("1.2.0", &ours);
        home.registry("0.60.0", "1.2.0", &ours);
        let app = home.start();
        assert_eq!(
            app.page("/"),
            "<title>screens 1.2.0</title>",
            "{}",
            app.printed
        );
    }

    #[test]
    fn newer_screens_are_offered_and_take_over_while_the_app_runs() {
        let home = Home::new("offered").with_installer();
        let ours = home.contract();
        install(&home.store().join("1.0.0"), "1.0.0", &ours);
        home.publish("1.1.0", &ours);
        home.registry("0.60.0", "1.1.0", &ours);
        let app = home.start();
        assert_eq!(app.page("/"), "<title>screens 1.0.0</title>");

        let offered = app.call("GET", "/api/updates");
        assert_eq!(offered["screens"]["version"], "1.0.0", "{offered}");
        assert_eq!(offered["screens"]["ready"], "1.1.0", "{offered}");
        assert_eq!(offered["plugin"]["newest"], "0.60.0", "{offered}");

        let done = app.call("POST", "/api/updates/screens");
        assert_eq!(done["screens"]["version"], "1.1.0", "{done}");
        assert_eq!(done["screens"]["ready"], serde_json::Value::Null, "{done}");
        assert_eq!(app.page("/"), "<title>screens 1.1.0</title>");
    }

    #[test]
    fn an_update_that_fails_its_check_leaves_the_screens_that_were_served() {
        let home = Home::new("tampered").with_installer();
        let ours = home.contract();
        install(&home.store().join("1.0.0"), "1.0.0", &ours);
        home.publish("1.1.0", &ours);
        std::fs::write(
            home.mirror().join("app-v1.1.0/nightshift-ui-1.1.0.tar.gz"),
            "another file",
        )
        .unwrap();
        home.registry("0.60.0", "1.1.0", &ours);
        let app = home.start();
        app.call("GET", "/api/updates");
        let refused = app.call("POST", "/api/updates/screens");
        assert_eq!(refused["error"], "update-failed", "{refused}");
        assert_eq!(app.page("/"), "<title>screens 1.0.0</title>");
    }

    #[test]
    fn screens_a_person_pinned_are_never_offered_over() {
        let home = Home::new("kept").with_installer();
        let ours = home.contract();
        install(&home.store().join("1.0.0"), "1.0.0", &ours);
        std::fs::write(home.store().join("pinned"), "1.0.0\n").unwrap();
        home.publish("1.1.0", &ours);
        home.registry("0.60.0", "1.1.0", &ours);
        let app = home.start();
        let report = app.call("GET", "/api/updates");
        assert_eq!(report["screens"]["ready"], serde_json::Value::Null);
        app.call("POST", "/api/updates/screens");
        assert_eq!(app.page("/"), "<title>screens 1.0.0</title>");
    }

    #[test]
    fn with_the_look_turned_off_nothing_is_asked_until_a_person_asks() {
        let home = Home::new("off").with_installer();
        let ours = home.contract();
        install(&home.store().join("1.0.0"), "1.0.0", &ours);
        home.publish("1.1.0", &ours);
        home.registry("0.60.0", "1.1.0", &ours);
        let app = home.start();
        app.send("PUT", "/api/settings", r#"{"updateChecks":false}"#);
        let quiet = app.call("GET", "/api/updates");
        assert_eq!(quiet["checkedAt"], serde_json::Value::Null, "{quiet}");
        let asked = app.call("POST", "/api/updates");
        assert_eq!(asked["screens"]["ready"], "1.1.0", "{asked}");
    }
}

#[cfg(unix)]
#[test]
fn only_the_installers_own_options_go_back_to_the_launcher() {
    use std::os::unix::fs::PermissionsExt;
    let root = std::env::temp_dir().join(format!("ns-install-ui-{}", std::process::id()));
    std::fs::create_dir_all(root.join("runtime")).expect("the folder is made");
    let (launcher, called) = (root.join("runtime/ns"), root.join("called"));
    let script = format!(
        "#!/bin/sh\nprintf '%s\\n' \"$*\" >> '{}'\n",
        called.display()
    );
    std::fs::write(&launcher, script).expect("the launcher is written");
    std::fs::set_permissions(&launcher, std::fs::Permissions::from_mode(0o755)).expect("runs");
    let run = |args: &[&str]| {
        std::process::Command::new(env!("CARGO_BIN_EXE_ns"))
            .arg("install-ui")
            .args(args)
            .env("NIGHTSHIFT_PLUGIN_ROOT", &root)
            .output()
            .expect("ns runs")
    };
    for args in [&["--help"][..], &["-h"], &["--nope", "1"], &["--version"]] {
        let out = run(args);
        assert_eq!(out.status.code(), Some(2), "{args:?}");
        assert!(!out.stdout.is_empty(), "{args:?} says how it is used");
    }
    assert!(!called.exists(), "the launcher would start the core again");
    assert_eq!(run(&["--list"]).status.code(), Some(0));
    let calls = std::fs::read_to_string(&called).expect("it was called");
    assert_eq!(calls, "install-ui --list\n");
    std::fs::remove_dir_all(&root).expect("removed");
}
