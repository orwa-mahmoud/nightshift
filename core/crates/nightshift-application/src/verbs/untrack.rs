//! `ns untrack`: whether commits that hold named files were pushed, and a copy of the history
//! outside the repository. Nothing here rewrites, untracks, commits or pushes.

use std::path::PathBuf;

use serde_json::Value;

use crate::checkout::out_of_git;

const USAGE: &str = include_str!("../../usage/untrack.txt");

struct Asked {
    project: PathBuf,
    repository: Option<PathBuf>,
    json: bool,
    held: Option<Vec<String>>,
    copy: bool,
}

fn fail(message: &str, code: u8) -> u8 {
    eprintln!("untrack: {message}");
    code
}

fn parse(args: &[String]) -> Result<Asked, u8> {
    let mut asked = Asked {
        project: super::default_project(),
        repository: None,
        json: false,
        held: None,
        copy: false,
    };
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--project" => {
                let Some(v) = args.get(i + 1) else {
                    return Err(fail("--project needs a value", 2));
                };
                asked.project = v.into();
                i += 1;
            }
            "--repository" => {
                let Some(v) = args.get(i + 1) else {
                    return Err(fail("--repository needs a value", 2));
                };
                asked.repository = Some(v.into());
                i += 1;
            }
            "--json" => asked.json = true,
            "--copy" => asked.copy = true,
            "--held" => {
                asked.held.get_or_insert_default();
            }
            "-h" | "--help" => {
                print!("{}", super::help(USAGE));
                return Err(2);
            }
            other if other.starts_with('-') => {
                return Err(fail(&format!("unknown argument: {other}"), 2));
            }
            path => match asked.held.as_mut() {
                Some(paths) => paths.push(path.to_owned()),
                None => return Err(fail(&format!("unknown argument: {path}"), 2)),
            },
        }
        i += 1;
    }
    match (asked.copy, asked.held.as_ref()) {
        (true, Some(_)) => Err(fail("--copy takes no --held", 2)),
        (false, None) => Err(fail("name --held PATH... or --copy", 2)),
        (false, Some(paths)) if paths.is_empty() => {
            Err(fail("--held needs the files to look for", 2))
        }
        _ => Ok(asked),
    }
}

fn print_answer(asked: &Asked, v: &Value) {
    if asked.json {
        println!("{v}");
    } else if asked.copy {
        println!("{}", out_of_git::print_copy(v));
    } else {
        println!("{}", out_of_git::print_held(v));
    }
}

/// `ns untrack [--project DIR] [--repository DIR] [--json] --held PATH... | --copy`.
/// Exit: 0 done · 1 refused · 2 usage.
pub fn run(args: &[String]) -> u8 {
    let asked = match parse(args) {
        Ok(a) => a,
        Err(code) => return code,
    };
    let done = if asked.copy {
        out_of_git::copy(&asked.project, asked.repository.as_deref())
    } else {
        out_of_git::held(
            &asked.project,
            asked.repository.as_deref(),
            asked.held.as_deref().unwrap_or(&[]),
        )
    };
    match done {
        Ok(v) => {
            print_answer(&asked, &v);
            0
        }
        Err(why) => fail(&why, 1),
    }
}
