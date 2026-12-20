//! `ns hosts` reports each host the way the shell runtime does: installed or not, the version
//! token, the sign-in answer and the model list, from fake CLIs that print known text.

use std::path::Path;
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

#[test]
fn hosts_matches_the_shell_runtime() {
    let root = std::env::temp_dir().join(format!("ns-hosts-contract-{}", std::process::id()));
    let bin = root.join("bin");
    std::fs::create_dir_all(&bin).expect("the folder is created");
    std::fs::create_dir_all(root.join("project/.nightshift")).expect("the project is created");
    std::fs::write(
        root.join("project/.nightshift/rules.json"),
        "{\"agents\": {\"custom\": {\"my-cli\": {\"command\": \"mycli --shift\"}, \"gone\": {\"command\": \"nope x\"}}}}\n",
    )
    .expect("the rules are written");
    fake_program(&bin, "mycli", &[]);
    fake_program(
        &bin,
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
        &bin,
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
        &bin,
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
        assert_eq!(
            run(native, &path, &project),
            run(shell, &path, &project),
            "ns hosts {args:?}"
        );
    }
    crate::support::clean(&root);
}
