//! `ns hosts` reports each host the way the shell runtime does: installed or not, the version
//! token, the sign-in answer and the model list, from fake CLIs that print known text.

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::support::{fake_program, system_path, Answer};

fn run(mut command: Command, path: &str, project: &Path) -> (String, String, i32) {
    command
        .env("PATH", path)
        // Each host's plugin folders and the person's own configuration are read under the home.
        .env("HOME", project.parent().expect("the test's folder"))
        .env_remove("XDG_CONFIG_HOME")
        .env_remove("NIGHTSHIFT_SHIFT")
        .env("CLAUDE_PROJECT_DIR", project)
        .current_dir(project);
    crate::support::execute(command, None)
}

/// The agents' programs in `bin`, each answering as its own does.
fn agents_in(bin: &Path) {
    fake_program(bin, "mycli", &[]);
    fake_program(
        bin,
        "claude",
        &[
            Answer {
                arg: "--version",
                out: &["2.1.3 (Claude Code)"],
                err: &["warning: old"],
            },
            Answer {
                arg: "auth",
                out: &["{\"loggedIn\": true}"],
                err: &[],
            },
        ],
    );
    fake_program(
        bin,
        "codex",
        &[
            Answer {
                arg: "--version",
                out: &["codex-cli 0.9.1"],
                err: &[],
            },
            Answer {
                arg: "login",
                out: &[],
                err: &["Not logged in"],
            },
        ],
    );
    fake_program(
        bin,
        "agent",
        &[
            Answer {
                arg: "--version",
                out: &["2026.12.10"],
                err: &[],
            },
            Answer {
                arg: "status",
                out: &["Logged in as x"],
                err: &[],
            },
            Answer {
                arg: "--list-models",
                out: &[
                    "auto - Auto",
                    "gpt-5 - GPT 5 (default)",
                    "bad id - x",
                    "auto - again",
                    "\tsonnet\tSonnet",
                ],
                err: &[],
            },
        ],
    );
}

#[test]
fn hosts_matches_the_shell_runtime() {
    let root = std::env::temp_dir().join(format!("ns-hosts-contract-{}", std::process::id()));
    let bin = root.join("bin");
    std::fs::create_dir_all(&bin).expect("the folder is created");
    std::fs::create_dir_all(root.join("project/.nightshift")).expect("the project is created");
    crate::support::write_record(
        root.join("project/.nightshift/rules.json"),
        "{\"agents\": {\"custom\": {\"my-cli\": {\"command\": \"mycli --shift\"}, \"gone\": {\"command\": \"nope x\"}}}}\n",
    )
    .expect("the rules are written");
    agents_in(&bin);
    let path = system_path(&bin);
    let project = root.join("project");
    let script =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../plugins/nightshift/runtime/hosts.sh");
    for args in [
        vec![],
        vec!["claude"],
        vec!["cursor"],
        vec!["antigravity"],
        vec!["nobody"],
        vec!["--help"],
    ] {
        let mut shell = Command::new("/bin/bash");
        shell.arg(&script).args(&args);
        let mut native = Command::new(env!("CARGO_BIN_EXE_ns"));
        native.arg("hosts").args(&args);
        let (mut out, said, code) = run(native, &path, &project);
        if cfg!(windows) {
            // The recorded answers name the programs of a computer that gives them no ending.
            out = out.replace(".cmd\n", "\n");
        }
        assert_eq!(
            (out, said, code),
            run(shell, &path, &project),
            "ns hosts {args:?}"
        );
    }
    // An agent the project adds is answered by its name too.
    let added = |rest: &[&str]| {
        let mut native = Command::new(env!("CARGO_BIN_EXE_ns"));
        native.arg("hosts").args(rest);
        run(native, &path, &project)
    };
    let (out, said, code) = added(&["my-cli"]);
    assert_eq!(code, 0, "{said}");
    assert_eq!(out, "custom my-cli\ncommand mycli\ninstalled yes\n");
    let (out, said, code) = added(&["--json", "gone"]);
    assert_eq!(code, 0, "{said}");
    let facts: serde_json::Value = serde_json::from_str(&out).expect("the answer is JSON");
    assert_eq!(facts["custom"], "gone");
    assert_eq!(facts["installed"], false);
    crate::support::clean(&root);
}

#[test]
fn each_host_says_whether_a_workers_tools_can_be_selected() {
    let root = std::env::temp_dir().join(format!("ns-hosts-tools-{}", std::process::id()));
    let bin = root.join("bin");
    std::fs::create_dir_all(&bin).expect("the folder is created");
    std::fs::create_dir_all(root.join("project")).expect("the project is created");
    let mut native = Command::new(env!("CARGO_BIN_EXE_ns"));
    native.args(["hosts", "--json"]);
    let (out, err, code) = run(native, &system_path(&bin), &root.join("project"));
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    let hosts: serde_json::Value = serde_json::from_str(&out).expect("the hosts as JSON");
    let selects: Vec<(&str, Option<bool>)> = hosts
        .as_array()
        .expect("one entry per host")
        .iter()
        .map(|h| {
            (
                h["host"].as_str().unwrap_or_default(),
                h["capabilities"]["toolSelection"].as_bool(),
            )
        })
        .collect();
    assert_eq!(
        selects,
        [
            ("antigravity", Some(false)),
            ("claude", Some(true)),
            ("codex", Some(true)),
            ("cursor", Some(false)),
        ]
    );
    crate::support::clean(&root);
}

/// A project, a `codex` that lists gpt-5 at low and at high and a smaller model without efforts, and
/// a `claude` that lists `opus` at low and at high and names the model behind it.
struct Listing {
    root: PathBuf,
    project: PathBuf,
}

impl Listing {
    fn new(name: &str) -> Self {
        let root = std::env::temp_dir().join(format!("ns-{name}-{}", std::process::id()));
        let project = root.join("project");
        std::fs::create_dir_all(root.join("bin")).expect("the folder is created");
        std::fs::create_dir_all(project.join(".nightshift")).expect("the project is created");
        crate::support::write_record(project.join(".nightshift/state-version"), "5\n")
            .expect("the layout");
        crate::support::write_record(project.join(".nightshift/rules.json"), "{}\n")
            .expect("the rules");
        fake_program(
            &root.join("bin"),
            "codex",
            &[
                Answer {
                    arg: "--version",
                    out: &["codex-cli 0.9.1"],
                    err: &[],
                },
                Answer {
                    arg: "debug",
                    out: &["{\"models\":[{\"slug\":\"gpt-5\",\"supported_reasoning_levels\":[{\"effort\":\"low\"},{\"effort\":\"high\"}]},{\"slug\":\"gpt-5-mini\"}]}"],
                    err: &[],
                },
            ],
        );
        fake_program(
            &root.join("bin"),
            "claude",
            &[Answer {
                arg: "-p",
                out: &["{\"type\":\"control_response\",\"response\":{\"response\":{\"models\":[{\"value\":\"opus\",\"resolvedModel\":\"claude-opus-9\",\"supportedEffortLevels\":[\"low\",\"high\"]}]}}}"],
                err: &[],
            }],
        );
        Self { root, project }
    }

    fn ns(&self, args: &[&str]) -> (String, String, i32) {
        let mut command = Command::new(env!("CARGO_BIN_EXE_ns"));
        command
            .args(args)
            .env("XDG_DATA_HOME", self.root.join("data"));
        run(command, &system_path(&self.root.join("bin")), &self.project)
    }
}

impl Drop for Listing {
    fn drop(&mut self) {
        crate::support::clean(&self.root);
    }
}

/// The full name a host gives for a model it lists by a short one counts as listed: it is taken with
/// nothing said, at the efforts the short name takes, and `ns hosts` prints both names.
#[test]
fn a_command_takes_a_listed_model_by_its_full_name() {
    let listing = Listing::new("hosts-full-name");
    let set = |model: &str, effort: &str| {
        listing.ns(&[
            "agents", "--role", "builder", "--host", "claude", "--model", model, "--effort", effort,
        ])
    };
    let (listed, _, _) = listing.ns(&["hosts", "claude"]);
    assert!(
        listed.contains("model opus full-name claude-opus-9\n"),
        "{listed}"
    );
    for name in ["opus", "claude-opus-9"] {
        let (out, said, code) = set(name, "high");
        assert_eq!((said.as_str(), code), ("", 0));
        assert!(out.contains(&format!("model {name}")), "{out}");
        let (_, said, code) = set(name, "xhigh");
        assert_eq!(code, 2, "{said}");
        assert!(said.contains("at low, high, not at xhigh"), "{said}");
    }
    let (_, said, code) = set("claude-opus-8", "high");
    assert_eq!(code, 0, "{said}");
    assert!(
        said.contains("claude did not list the model claude-opus-8"),
        "{said}"
    );
}

/// A schedule may give an effort alone: the agent runs its own model, which is one it lists.
#[test]
fn a_schedule_takes_an_effort_one_of_the_agents_models_runs_at() {
    let listing = Listing::new("hosts-effort");
    let add = |effort: &str| {
        let what = ["schedule", "add", "--name", "Tidy", "--prompt", "Tidy up."];
        let when = ["--cadence", "daily", "--time", "07:00"];
        let who = ["--host", "codex", "--effort", effort];
        listing.ns(&[&what[..], &when, &who].concat())
    };
    assert_eq!(add("hihg").2, 0, "nothing was listed yet");
    listing.ns(&["hosts", "codex"]);
    let (_, said, code) = add("hihg");
    assert_eq!(code, 1);
    assert!(
        said.contains("codex runs its models at low, high, not at hihg"),
        "{said}"
    );
    assert_eq!(add("high").2, 0);
}

/// What a host last listed is what a command compares with: a model it did not list is taken and
/// said to be unlisted, and an effort its listed model lacks is refused with the ones it takes.
#[test]
fn a_command_says_a_model_is_unlisted_and_refuses_an_effort_the_model_lacks() {
    let listing = Listing::new("hosts-models");
    let project = &listing.project;
    let rules = project.join(".nightshift/rules.json");
    let ns = |args: &[&str]| listing.ns(args);
    let set = |model: &str, effort: &str| {
        ns(&[
            "agents", "--role", "builder", "--host", "codex", "--model", model, "--effort", effort,
        ])
    };
    let (_, said, code) = set("gpt-9", "low");
    assert_eq!((said.as_str(), code), ("", 0), "nothing was listed yet");
    let (listed, _, _) = ns(&["hosts", "codex"]);
    assert!(listed.contains("model gpt-5"), "{listed}");
    let (_, said, code) = set("gpt-5", "high");
    assert_eq!((said.as_str(), code), ("", 0));
    let held = crate::support::read_record(&rules).expect("the rules");
    let (_, said, code) = set("gpt-5", "xhigh");
    assert_eq!(code, 2);
    assert!(
        said.contains("codex runs gpt-5 at low, high, not at xhigh"),
        "{said}"
    );
    assert_eq!(
        crate::support::read_record(&rules).expect("the rules"),
        held
    );
    let (out, said, code) = set("gpt-9", "xhigh");
    assert_eq!(code, 0, "{said}");
    assert!(out.contains("model gpt-9"), "{out}");
    assert!(
        said.contains("codex did not list the model gpt-9"),
        "{said}"
    );
    // An agent a plan's line has already stays beside a new one.
    let plan = project.join(".nightshift/plans/later");
    std::fs::create_dir_all(&plan).expect("the plan's folder");
    crate::support::write_record(
        plan.join("punch-list.md"),
        "# Later\n\n## Items\n\n- [ ] **1. One.** <!-- id: aa11 -->\n  - Fallback: codex model gpt-5 effort xhigh\n",
    )
    .expect("the plan is written");
    let fallback = |spec: &str| {
        ns(&[
            "agents",
            "--plan",
            "later",
            "--item",
            "aa11",
            "--fallback",
            spec,
        ])
    };
    let (out, said, code) =
        fallback("codex model gpt-5 effort xhigh; codex model gpt-5 effort low");
    assert_eq!(code, 0, "{said}");
    assert!(
        out.contains("effort xhigh") && out.contains("effort low"),
        "{out}"
    );
    let (_, said, code) = fallback("codex model gpt-5 effort max");
    assert_eq!(code, 2, "{said}");
}

/// A `PATH` with `dirs` first, in that order, then the system's own program folders only.
fn path_of(dirs: &[&Path]) -> String {
    let mut path = system_path(dirs.last().expect("a folder"));
    let sep = if cfg!(windows) { ';' } else { ':' };
    for dir in dirs.iter().rev().skip(1) {
        path = format!("{}{sep}{path}", dir.display());
    }
    path
}

/// A program called `agent` that is not Cursor: it answers a version and a sign-in, and its help
/// does not say it is Cursor's CLI.
fn impostor(dir: &Path) {
    fake_program(
        dir,
        "not-cursor",
        &[
            Answer {
                arg: "--version",
                out: &["9.9.9"],
                err: &[],
            },
            Answer {
                arg: "status",
                out: &["Logged in as impostor"],
                err: &[],
            },
            Answer {
                arg: "--help",
                out: &["Start the other agent"],
                err: &[],
            },
        ],
    );
    let from = dir.join(if cfg!(windows) {
        "not-cursor.cmd"
    } else {
        "not-cursor"
    });
    let to = dir.join(if cfg!(windows) { "agent.cmd" } else { "agent" });
    std::fs::rename(&from, &to).expect("the impostor is named agent");
}

/// Cursor's own CLI, under the alias, signed in.
fn cursor_cli(dir: &Path) {
    fake_program(
        dir,
        "cursor-agent",
        &[
            Answer {
                arg: "--version",
                out: &["2026.12.10"],
                err: &[],
            },
            Answer {
                arg: "status",
                out: &["Logged in as x"],
                err: &[],
            },
            Answer {
                arg: "--list-models",
                out: &["auto - Auto"],
                err: &[],
            },
        ],
    );
}

#[test]
fn cursor_is_signed_in_when_another_program_called_agent_is_first_on_path() {
    let root = std::env::temp_dir().join(format!("ns-hosts-cursor-real-{}", std::process::id()));
    let first = root.join("first");
    let later = root.join("later");
    std::fs::create_dir_all(&first).expect("the folder is created");
    std::fs::create_dir_all(&later).expect("the folder is created");
    std::fs::create_dir_all(root.join("project/.nightshift")).expect("the project is created");
    impostor(&first);
    cursor_cli(&later);
    let mut native = Command::new(env!("CARGO_BIN_EXE_ns"));
    native.args(["hosts", "cursor"]);
    let (out, err, code) = run(native, &path_of(&[&first, &later]), &root.join("project"));
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert!(out.contains("installed yes"), "{out}");
    assert!(out.contains("signed-in yes"), "{out}");
    assert!(
        out.contains(&later.join("cursor-agent").display().to_string())
            || out.contains("cursor-agent"),
        "{out}"
    );
    assert!(out.contains("warning"), "{out}");
    crate::support::clean(&root);
}

#[test]
fn with_no_real_cursor_hosts_names_the_program_found_instead() {
    let root = std::env::temp_dir().join(format!("ns-hosts-cursor-gone-{}", std::process::id()));
    let bin = root.join("bin");
    std::fs::create_dir_all(&bin).expect("the folder is created");
    std::fs::create_dir_all(root.join("project/.nightshift")).expect("the project is created");
    impostor(&bin);
    let mut native = Command::new(env!("CARGO_BIN_EXE_ns"));
    native.args(["hosts", "cursor"]);
    let (out, err, code) = run(native, &path_of(&[&bin]), &root.join("project"));
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert!(out.contains("installed not installed"), "{out}");
    assert!(out.contains("found"), "{out}");
    assert!(out.contains("is not Cursor"), "{out}");
    assert!(out.contains("ns hosts cursor --program"), "{out}");
    crate::support::clean(&root);
}

/// A person whose Cursor is somewhere `PATH` does not find says where it is, once for the computer;
/// a program that is not Cursor's is refused, and what was kept stays.
#[test]
fn a_person_names_the_program_of_a_host_and_another_tools_is_refused() {
    let root = std::env::temp_dir().join(format!("ns-hosts-named-{}", std::process::id()));
    let (first, own) = (root.join("first"), root.join("own"));
    for dir in [&first, &own, &root.join("project/.nightshift")] {
        std::fs::create_dir_all(dir).expect("the folder is created");
    }
    impostor(&first);
    cursor_cli(&own);
    let file = |dir: &Path, name: &str| {
        let ending = if cfg!(windows) { ".cmd" } else { "" };
        dir.join(format!("{name}{ending}")).display().to_string()
    };
    let hosts = |args: &[&str]| {
        let mut native = Command::new(env!("CARGO_BIN_EXE_ns"));
        native.arg("hosts").args(args);
        native.env("XDG_CONFIG_HOME", root.join("config"));
        native.env("APPDATA", root.join("config"));
        run(native, &path_of(&[&first]), &root.join("project"))
    };
    let real = file(&own, "cursor-agent");
    // An answer is read with one kind of slash on every system.
    let told = format!("path {}\n", real.replace('\\', "/"));
    let (out, err, code) = hosts(&["cursor", "--program", &real]);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert!(out.contains(&told), "{out}");

    let (_, err, code) = hosts(&["cursor", "--program", &file(&first, "agent")]);
    assert_eq!(code, 1, "{err}");
    assert!(err.contains("is not Cursor's CLI"), "{err}");
    let (out, _, _) = hosts(&["cursor"]);
    assert!(out.contains(&told), "{out}");
    assert!(out.contains("signed-in yes"), "{out}");

    let (out, _, code) = hosts(&["cursor", "--program", ""]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("installed not installed"), "{out}");
    crate::support::clean(&root);
}
