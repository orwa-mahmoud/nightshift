//! `ns send-message`: send a running shift a question or an answer, appended under
//! `## Owner · <time>` in the run's messages file, then print that file's path. Without `--text`
//! the message is read from stdin. Exit 0 sent, 1 usage or refused.

use std::io::Read as _;
use std::path::PathBuf;

use nightshift_infra::messages::{self, Author};
use nightshift_infra::site::Site;
use nightshift_infra::workspace::workspace_root;

const USAGE: &str = include_str!("../../usage/send-message.txt");

fn fail(message: &str) -> u8 {
    eprintln!("send-message: {message}");
    1
}

/// `ns send-message --project DIR [--run NAME] [--text TEXT]`.
pub fn run(args: &[String]) -> u8 {
    let mut project: PathBuf = super::project_from(&[
        "CLAUDE_PROJECT_DIR",
        "CODEX_PROJECT_DIR",
        "CURSOR_PROJECT_DIR",
    ]);
    let (mut run, mut text) = (String::new(), None);
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            a @ ("--project" | "--run" | "--text") => {
                let Some(v) = args.get(i + 1) else {
                    return fail(&format!("{a} needs a value"));
                };
                match a {
                    "--project" => project = v.into(),
                    "--run" => v.clone_into(&mut run),
                    _ => text = Some(v.clone()),
                }
                i += 2;
            }
            "-h" | "--help" => {
                print!("{USAGE}");
                return 1;
            }
            other => return fail(&format!("unknown argument: {other}")),
        }
    }
    let text = if let Some(t) = text {
        t
    } else {
        let mut buf = String::new();
        if let Err(e) = std::io::stdin().read_to_string(&mut buf) {
            return fail(&format!("the message could not be read from stdin: {e}"));
        }
        buf.trim_end_matches('\n').to_owned()
    };
    if text.chars().all(char::is_whitespace) {
        return fail("the message is empty");
    }
    let Ok(ws) = workspace_root(&project) else {
        return fail(&format!("no workspace at {}", project.display()));
    };
    let ns = ws.join(nightshift_domain::layout::STATE_FOLDER);
    if !ns.is_dir() || std::fs::symlink_metadata(&ns).is_ok_and(|m| m.file_type().is_symlink()) {
        return fail(&format!("no .nightshift/ at {}", ws.display()));
    }
    let named = (!run.is_empty()).then_some(run);
    let site = match Site::choose(&ws, named) {
        Ok(site) => site,
        Err(e) => return fail(&e),
    };
    if let Err(e) = messages::append(&site, Author::Owner, &text) {
        eprintln!("messages: {e}");
        return 1;
    }
    println!("{}", site.path("messages").unwrap_or_default().display());
    0
}
