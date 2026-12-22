//! `ns person`: the name the person's records carry and the name they give the computer, printed or
//! changed. Both are the person's own for every project and live in their user folder. Exit 0
//! printed or kept, 1 refused, 2 usage.

use std::path::{Path, PathBuf};

use nightshift_infra::person::{self, Nameless};
use nightshift_infra::site::Site;
use nightshift_infra::workspace::workspace_root;
use nightshift_infra::{git, paths};

const USAGE: &str = include_str!("../../usage/person.txt");

struct Args {
    project: PathBuf,
    name: Option<String>,
    computer: Option<String>,
}

fn parse(args: &[String]) -> Result<Args, u8> {
    let usage = |message: &str| {
        eprintln!("person: {message}");
        2
    };
    let mut a = Args {
        project: super::default_project(),
        name: None,
        computer: None,
    };
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "-h" | "--help" => {
                print!("{USAGE}");
                return Err(2);
            }
            flag @ ("--project" | "--name" | "--computer") => {
                let value = rest
                    .next()
                    .ok_or_else(|| usage(&format!("{flag} needs a value")))?;
                match flag {
                    "--project" => a.project = value.into(),
                    "--name" => a.name = Some(value.clone()),
                    _ => a.computer = Some(value.clone()),
                }
            }
            other => return Err(usage(&format!("unknown argument: {other}"))),
        }
    }
    Ok(a)
}

/// The Git user name used in `project` while no name is set.
fn git_name(project: &Path) -> String {
    workspace_root(project)
        .ok()
        .and_then(|workspace| Site::open(&workspace, None).ok())
        .map_or_else(
            || git::user_name_in(project),
            |site| git::user_name(&site),
        )
}

/// One value as a line: `what`, then the value or the word that says there is none.
fn say(what: &str, value: &str, none: &str) {
    println!("{what} {}", if value.is_empty() { none } else { value });
}

/// `ns person`.
pub fn run(args: &[String]) -> u8 {
    let a = match parse(args) {
        Ok(a) => a,
        Err(code) => return code,
    };
    let Some(folder) = paths::user_folder() else {
        return super::refuse(
            "name there is no user folder to keep it in",
            Some("set HOME, or APPDATA on Windows"),
        );
    };
    let setting = if a.name.is_none() && a.computer.is_none() {
        person::read(&folder).map_err(Nameless::Failed)
    } else {
        person::change(&folder, a.name.as_deref(), a.computer.as_deref())
    };
    match setting {
        Ok(set) => {
            say("name", &set.name, "not set");
            say("computer", &set.computer, "not set");
            say("git", &git_name(&a.project), "none");
            0
        }
        Err(nameless) => super::refuse(&nameless.what(), Some(nameless.repair())),
    }
}
