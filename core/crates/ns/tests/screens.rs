//! `ns ui` and the app's screens: among the versions in the per-user store and the screens beside
//! the core, the running app serves the newest one built for its contract and says so.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{channel, Receiver};
use std::time::{Duration, Instant};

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
        let mut command = Command::new(env!("CARGO_BIN_EXE_ns"));
        command
            .arg("ui")
            .args(args)
            .env_remove("NIGHTSHIFT_APP_UI_ROOT")
            .env("NIGHTSHIFT_PLUGIN_ROOT", self.root.join("plugin"))
            .env("HOME", &self.root)
            .env("USERPROFILE", &self.root)
            .env("XDG_DATA_HOME", self.root.join("data"))
            .env("LOCALAPPDATA", self.root.join("data"))
            .env("XDG_CONFIG_HOME", self.root.join("config"))
            .env("APPDATA", self.root.join("config"))
            .stdin(Stdio::null())
            .stderr(Stdio::piped());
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
        let mut all = vec!["--port", "0", "--no-open"];
        all.extend_from_slice(args);
        let mut child = home.command(&all).stdout(Stdio::piped()).spawn().unwrap();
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
