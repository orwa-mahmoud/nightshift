//! `ns projects` keeps the same list as the shell runtime: the same answers to add, list, remove
//! and found, and the same projects.md after each step.

use std::path::{Path, PathBuf};
use std::process::Command;

struct Side {
    config: PathBuf,
    native: bool,
}

impl Side {
    fn run(&self, home: &Path, cwd: &Path, args: &[&str]) -> (String, String, i32) {
        let mut command = if self.native {
            let mut c = Command::new(env!("CARGO_BIN_EXE_ns"));
            c.arg("projects");
            c
        } else {
            let mut c = Command::new("bash");
            c.arg(
                Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("../../../plugins/nightshift/runtime/projects.sh"),
            );
            c
        };
        let out = command
            .args(args)
            .env("XDG_CONFIG_HOME", &self.config)
            .env("HOME", home)
            .env_remove("CLAUDE_CONFIG_DIR")
            .env_remove("CODEX_HOME")
            .env("TMPDIR", "/nonexistent-tmp")
            .current_dir(cwd)
            .output()
            .expect("the command runs");
        let text = |b: &[u8]| {
            String::from_utf8_lossy(b).replace(&*self.config.to_string_lossy(), "<config>")
        };
        (
            text(&out.stdout),
            text(&out.stderr),
            out.status.code().unwrap_or(-1),
        )
    }

    fn list_file(&self) -> String {
        std::fs::read_to_string(self.config.join("nightshift/projects.md")).unwrap_or_default()
    }
}

#[test]
fn projects_matches_the_shell_runtime() {
    // Not under a temporary folder: the list records only lasting folders by itself.
    let root = std::env::current_dir()
        .expect("a working folder")
        .join("target/ns-projects-contract");
    let _ = std::fs::remove_dir_all(&root);
    let home = root.join("home");
    let alpha = home.join("work/alpha");
    let beta = home.join("work/beta");
    for dir in [&alpha, &beta, &home.join("work/plain")] {
        std::fs::create_dir_all(dir).expect("the folder is created");
    }
    std::fs::create_dir_all(beta.join(".nightshift")).expect("beta is a project");
    let sessions = home.join(".claude/projects/-beta");
    std::fs::create_dir_all(&sessions).expect("the sessions folder is created");
    std::fs::write(
        sessions.join("one.jsonl"),
        format!("{{\"cwd\":\"{}\"}}\n", beta.join("src").display()),
    )
    .expect("the session is written");
    std::fs::create_dir_all(beta.join("src")).expect("the folder is created");

    let shell = Side {
        config: root.join("config-shell"),
        native: false,
    };
    let native = Side {
        config: root.join("config-native"),
        native: true,
    };
    let (a, b) = (
        alpha.to_string_lossy().into_owned(),
        beta.to_string_lossy().into_owned(),
    );
    let steps: Vec<Vec<&str>> = vec![
        vec!["list"],
        vec!["found"],
        vec!["add", &a],
        vec!["add", &a],
        vec!["add", &b],
        vec!["found"],
        vec!["list"],
        vec!["remove", &a],
        vec!["remove", &a],
        vec!["add", "work/plain"],
        vec!["add", "/no/such/folder"],
        vec!["list", "x"],
        vec!["remove"],
        vec!["bogus", "two", "three"],
        vec!["--bogus"],
        vec![],
    ];
    for step in steps {
        assert_eq!(
            native.run(&home, &home, &step),
            shell.run(&home, &home, &step),
            "projects {step:?}"
        );
        assert_eq!(
            native.list_file(),
            shell.list_file(),
            "projects.md after {step:?}"
        );
    }
    let _ = std::fs::remove_dir_all(&root);
}
