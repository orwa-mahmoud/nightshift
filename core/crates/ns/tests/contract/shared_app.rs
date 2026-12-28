//! One app server for a person: a second start opens the one that runs, starts at once make one, a
//! record left by a crash is no obstacle, and nothing that is not the person's server sees the key.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::channel;
use std::time::Duration;

use nightshift_application::project::state_dir::HOOK_COPIES_AT_TOP;
use serde_json::{json, Value};

use crate::support::{system_path, Fixture};

/// A person's home, with two projects in it and no agent installed.
struct Person {
    f: Fixture,
    started: Vec<Child>,
}

impl Drop for Person {
    fn drop(&mut self) {
        for child in &mut self.started {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

/// What a program on Windows finds the person's folders and the system by; nothing elsewhere.
fn windows_person(home: &Path) -> Vec<(&'static str, std::ffi::OsString)> {
    if !cfg!(windows) {
        return Vec::new();
    }
    let system = [
        "SystemRoot",
        "SystemDrive",
        "TEMP",
        "TMP",
        "PATHEXT",
        "USERNAME",
        "ComSpec",
    ];
    let mut all: Vec<_> = system
        .into_iter()
        .filter_map(|name| Some((name, std::env::var_os(name)?)))
        .collect();
    all.extend([
        ("USERPROFILE", home.into()),
        ("APPDATA", home.join("config").into()),
        ("LOCALAPPDATA", home.join("data").into()),
    ]);
    all
}

/// The address, the page and the code of a link a start printed.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Link {
    port: u16,
    page: String,
    code: String,
}

impl Person {
    fn new(name: &str) -> Self {
        let f = Fixture::new(name);
        for project in ["harbor", "keel"] {
            let state = f.project.join(project).join(".nightshift");
            std::fs::create_dir_all(state.join("plans/night-work")).expect("a project");
            crate::support::write_record(state.join("state-version"), "5\n").expect("its version");
            crate::support::write_record(
                state.join("plans/night-work/punch-list.md"),
                "# Punch List — Night Work\n\n## Items\n\n- [ ] **1. One.**\n",
            )
            .expect("a plan");
        }
        Self {
            f,
            started: Vec::new(),
        }
    }

    fn command(&self, folder: &str, args: &[&str]) -> Command {
        let home = self.f.project.join("home");
        std::fs::create_dir_all(&home).expect("a home");
        let mut command = Command::new(env!("CARGO_BIN_EXE_ns"));
        command
            .args(["ui", "--no-open", "--port", "0"])
            .args(args)
            .current_dir(self.f.project.join(folder))
            .env_clear()
            .env("PATH", system_path(&home))
            .env("HOME", &home)
            .env("XDG_CONFIG_HOME", home.join("config"))
            .env("XDG_DATA_HOME", home.join("data"))
            .envs(windows_person(&home))
            .env("NIGHTSHIFT_KEYCHAIN", "memory")
            .env("NIGHTSHIFT_UPDATES_INDEX", "file:///nowhere/{package}")
            .env("NIGHTSHIFT_UI_MIRROR", "file:///nowhere/{version}")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        command
    }

    /// Starts a server, which goes on running; its link.
    fn serve(&mut self, folder: &str, args: &[&str]) -> Link {
        let mut child = self.command(folder, args).spawn().expect("ns ui starts");
        let out = child.stdout.take().expect("its output");
        self.started.push(child);
        let (send, link) = channel();
        std::thread::spawn(move || {
            for line in BufReader::new(out).lines().map_while(Result::ok) {
                if let Some(link) = link_of(&line) {
                    let _ = send.send(link);
                }
            }
        });
        link.recv_timeout(Duration::from_secs(30)).expect("a link")
    }

    /// Runs a start that ends by itself: its exit status, its link and all it said.
    fn opens(&self, folder: &str, args: &[&str]) -> (i32, Option<Link>, String) {
        let out = self.command(folder, args).output().expect("ns ui runs");
        let said = String::from_utf8_lossy(&out.stdout).into_owned();
        let link = said.lines().find_map(link_of);
        let said = said + &String::from_utf8_lossy(&out.stderr);
        (out.status.code().unwrap_or(-1), link, said)
    }

    /// The status the app answers a browser that gives the code of `link`.
    fn signs_in(&self, link: &Link) -> u16 {
        let body = json!({ "code": link.code }).to_string();
        let mut stream = std::net::TcpStream::connect(("127.0.0.1", link.port)).expect("the app");
        write!(
            stream,
            "POST /api/sign-in HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            link.port,
            body.len()
        )
        .expect("it is asked");
        let mut said = String::new();
        stream.read_to_string(&mut said).expect("it answers");
        let key = self.recorded()["key"].as_str().expect("a key").to_owned();
        assert!(!said.contains(&key), "{said}");
        said.split(' ')
            .nth(1)
            .and_then(|s| s.parse().ok())
            .expect("a status")
    }

    fn record(&self) -> PathBuf {
        let app = self.f.project.join("home/config/nightshift/app");
        assert!(
            app.is_dir(),
            "the app keeps its folder at {}",
            app.display()
        );
        app.join("server.json")
    }

    fn recorded(&self) -> Value {
        let text = crate::support::read_record(self.record()).expect("the record");
        serde_json::from_str(&text).expect("it reads")
    }

    fn rewrite(&self, change: impl Fn(&mut Value)) {
        let mut kept = self.recorded();
        change(&mut kept);
        crate::support::write_record(self.record(), kept.to_string())
            .expect("the record is written");
    }
}

fn link_of(line: &str) -> Option<Link> {
    let (address, code) = line
        .strip_prefix("http://127.0.0.1:")?
        .split_once("?code=")?;
    let (port, page) = address.split_at(address.find('/')?);
    Some(Link {
        port: port.parse().ok()?,
        page: page.to_owned(),
        code: code.to_owned(),
    })
}

#[test]
fn a_second_start_opens_the_running_app_at_its_own_project_or_plan() {
    let mut p = Person::new("shared-app");
    let first = p.serve("harbor", &["--project", "."]);
    assert!(first.page.starts_with("/projects/"), "{first:?}");
    let (code, second, said) = p.opens("keel", &["--plan", "Night Work"]);
    let second = second.expect("a link");
    assert_eq!(code, 0, "{said}");
    assert_eq!(second.port, first.port);
    assert_ne!(second.code, first.code, "each link signs a browser in");
    assert_eq!(p.signs_in(&second), 200);
    assert_eq!(p.signs_in(&second), 401, "once");
    assert_eq!(p.signs_in(&first), 200);
    assert!(second.page.ends_with("/plans/night-work"), "{second:?}");
    assert!(!second.page.starts_with(&first.page), "another project");
    assert!(
        crate::support::has_record(
            p.f.project
                .join("keel/.nightshift/plans/night-work/punch-list.md")
        ),
        "opening a plan starts nothing"
    );
    let (code, _, said) = p.opens("keel", &["--plan", "Nothing Here"]);
    assert_eq!(code, 1);
    assert!(
        said.contains("there is no waiting plan named Nothing Here; plans: night-work"),
        "{said}"
    );
    for folder in ["harbor", "home"] {
        let unnamed = p.opens(folder, &[]).1.expect("a link");
        assert_eq!(unnamed.page, "/", "from {folder}");
    }

    let own = p.serve("home", &["--isolated"]);
    assert_ne!(own.port, first.port);
    assert_eq!(p.recorded()["port"], first.port, "nobody finds that one");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let mode = std::fs::metadata(p.record())
            .expect("the record")
            .permissions()
            .mode();
        assert_eq!(mode & 0o077, 0, "only its owner reads the key");
    }
}

#[test]
fn a_folder_that_holds_only_the_hooks_own_record_is_no_project_to_open() {
    let mut p = Person::new("shared-app-hooks-only");
    let project = p.serve("harbor", &["--project", "."]);
    let list = p.f.project.join("home/config/nightshift/projects.md");
    let listed = crate::support::read_record(&list).expect("the project list");
    let left = p.f.project.join("home/.nightshift");
    std::fs::create_dir_all(&left).expect("a state folder");
    crate::support::write_record(
        left.join(HOOK_COPIES_AT_TOP),
        "1\tcodex\tone\t/copy\t1.0.0\n",
    )
    .expect("the hooks' record");

    let (code, link, said) = p.opens("home", &[]);
    let link = link.expect("a link");
    assert_eq!((code, link.page.as_str()), (0, "/"), "{said}");
    assert_eq!(link.port, project.port);
    let now = crate::support::read_record(&list).expect("the project list");
    assert_eq!(now, listed, "nothing is added to the list");

    let home = p.f.project.join("home").display().to_string();
    let (code, link, said) = p.opens("harbor", &["--project", &home]);
    assert_eq!((code, link), (1, None), "{said}");
    assert!(said.contains("holds no Nightshift project"), "{said}");
}

#[test]
fn a_plan_of_a_project_on_an_earlier_layout_is_answered_with_the_migration() {
    let p = Person::new("shared-app-older");
    let records = p.f.project.join("keel/.nightshift");
    crate::support::as_one_file(&records.join("plans/night-work"));
    crate::support::write_record(records.join("state-version"), "3\n").expect("its version");
    std::fs::create_dir_all(records.join("staging/plans")).expect("the earlier folder");
    std::fs::rename(
        records.join("plans/night-work/punch-list.md"),
        records.join("staging/plans/night-work.md"),
    )
    .expect("a plan where that layout keeps it");
    let (code, link, said) = p.opens("keel", &["--plan", "Night Work"]);
    assert_eq!((code, link), (1, None), "{said}");
    assert!(said.contains("ns migrate-state --apply"), "{said}");
    assert!(!said.contains("no waiting plan"), "{said}");
}

#[test]
fn starts_at_the_same_instant_make_one_server() {
    let mut p = Person::new("shared-app-race");
    let starts: Vec<Child> = (0..6)
        .map(|_| p.command("harbor", &[]).spawn().expect("ns ui starts"))
        .collect();
    let mut links = Vec::new();
    let mut left = Vec::new();
    for mut child in starts {
        let mut printed = BufReader::new(child.stdout.take().expect("its output")).lines();
        links.push(
            printed
                .by_ref()
                .map_while(Result::ok)
                .find_map(|l| link_of(&l))
                .expect("a link"),
        );
        left.push((child, printed));
    }
    let at = |l: &Link| (l.port, l.page.clone());
    assert!(links.iter().all(|l| at(l) == at(&links[0])), "{links:#?}");
    let serving = p.recorded()["pid"].as_str().expect("a process").to_owned();
    for (mut child, _printed) in left {
        if child.id().to_string() == serving {
            p.started.push(child);
        } else {
            assert!(child.wait().expect("it ends").success());
        }
    }
    assert_eq!(p.started.len(), 1);
}

#[test]
fn a_record_a_crash_left_is_no_obstacle_and_a_stranger_on_its_port_never_sees_the_key() {
    let mut p = Person::new("shared-app-crash");
    let first = p.serve("harbor", &[]);
    let mut crashed = p.started.pop().expect("the server");
    crashed.kill().expect("it is killed");
    crashed.wait().expect("it is gone");
    let next = p.serve("harbor", &[]);
    let key = p.recorded()["key"].as_str().expect("a key").to_owned();
    let stale = Link {
        port: next.port,
        ..first
    };
    assert_eq!(p.signs_in(&stale), 401, "a server of its own");
    assert_eq!(p.recorded()["port"], next.port);

    // A record that names a live process, on a port another program answers on.
    let stranger = TcpListener::bind(("127.0.0.1", 0)).expect("a port");
    let port = stranger.local_addr().expect("its address").port();
    let (send, heard) = channel();
    std::thread::spawn(move || {
        for stream in stranger.incoming().map_while(Result::ok) {
            let mut stream = stream;
            let mut asked = [0_u8; 4096];
            let n = stream.read(&mut asked).unwrap_or(0);
            let _ = send.send(String::from_utf8_lossy(&asked[..n]).into_owned());
            let _ = stream.write_all(
                b"HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: 14\r\n\r\n{\"proof\":\"me\"}",
            );
        }
    });
    p.rewrite(|kept| kept["port"] = json!(port));
    let last = p.serve("harbor", &[]);
    assert!(last.port != port && last.port != next.port);
    let asked = heard
        .recv_timeout(Duration::from_secs(10))
        .expect("it was asked to prove itself");
    assert!(asked.starts_with("GET /api/instance?word="), "{asked}");
    assert!(!asked.contains(&key), "{asked}");
    assert!(heard.try_recv().is_err(), "and was asked nothing more");
}

#[test]
fn an_app_of_another_version_is_named_and_not_opened() {
    let mut p = Person::new("shared-app-version");
    p.serve("harbor", &[]);
    for (field, other) in [("contract", json!("0".repeat(64))), ("format", json!(2))] {
        let before = p.recorded();
        p.rewrite(|kept| {
            kept[field] = other.clone();
            kept["core"] = json!("9.9.9");
        });
        let (code, link, said) = p.opens("harbor", &[]);
        assert_eq!((code, link), (1, None), "{field}: {said}");
        assert!(
            said.contains("Nightshift 9.9.9 is already running"),
            "{said}"
        );
        p.rewrite(|kept| *kept = before.clone());
    }
    assert_eq!(p.opens("harbor", &[]).0, 0);
}
