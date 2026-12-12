//! `ns hosts` reports each host the way the shell runtime does: installed or not, the version
//! token, the sign-in answer and the model list, from fake CLIs that print known text.

use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;
use std::process::Command;

fn fake(dir: &Path, name: &str, body: &str) {
    let path = dir.join(name);
    std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).expect("the fake is written");
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).expect("it runs");
}

fn run(mut command: Command, path: &str, project: &Path) -> (String, String, i32) {
    let out = command
        .env("PATH", path)
        .env_remove("NIGHTSHIFT_RUN")
        .env("CLAUDE_PROJECT_DIR", project)
        .current_dir(project)
        .output()
        .expect("the command runs");
    let text = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
    (
        text(&out.stdout),
        text(&out.stderr),
        out.status.code().unwrap_or(-1),
    )
}

#[test]
fn hosts_matches_the_shell_runtime() {
    let root = std::env::temp_dir().join(format!("ns-hosts-contract-{}", std::process::id()));
    let bin = root.join("bin");
    std::fs::create_dir_all(&bin).expect("the folder is created");
    std::fs::create_dir_all(root.join("project/.nightshift")).expect("the project is created");
    std::fs::write(
        root.join("project/.nightshift/rules.json"),
        "{\"workers\": {\"custom\": {\"my-cli\": {\"command\": \"mycli --run\"}, \"gone\": {\"command\": \"nope x\"}}}}\n",
    )
    .expect("the rules are written");
    fake(&bin, "mycli", "exit 0");
    fake(&bin, "claude", "case \"$1\" in --version) echo 'warning: old' >&2; echo '2.1.3 (Claude Code)';; auth) echo '{\"loggedIn\": true}';; esac");
    fake(
        &bin,
        "codex",
        "case \"$1\" in --version) echo 'codex-cli 0.9.1';; login) echo 'Not logged in' >&2;; esac",
    );
    fake(&bin, "agent", "case \"$1\" in --version) echo '2026.12.10';; status) echo 'Logged in as x';; --list-models) printf 'auto - Auto\\ngpt-5 - GPT 5 (default)\\nbad id - x\\nauto - again\\n\\tsonnet\\tSonnet\\n';; esac");
    let path = format!("{}:/usr/bin:/bin", bin.display());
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
    let _ = std::fs::remove_dir_all(&root);
}
