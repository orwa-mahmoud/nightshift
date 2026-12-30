//! `ns ask-agent`: put one short question to another agent and print its answer.

use std::io::Read as _;
use std::path::PathBuf;

use crate::app::question::{self, Asked};
use crate::host::host_adapter;
use crate::project::site::Site;
use crate::project::workspace::workspace_root;

const NAME: &str = "ask-agent";
const USAGE: &str = include_str!("../../usage/ask-agent.txt");
/// Stands for the question when it comes on the command's input.
const INPUT: &str = "-";
const WRONG: u8 = 2;

struct Args {
    project: PathBuf,
    asked: Asked,
}

/// The arguments; `None` when help was asked for.
fn parse(raw: &[String]) -> Result<Option<Args>, String> {
    let mut project = super::default_project();
    let mut asked = Asked::default();
    let mut words: Vec<String> = Vec::new();
    let mut rest = raw.iter();
    while let Some(a) = rest.next() {
        let into = match a.as_str() {
            "-h" | "--help" => return Ok(None),
            "--" => {
                asked.options = rest.cloned().collect();
                break;
            }
            "--project" => {
                project = PathBuf::from(rest.next().ok_or("--project needs a value")?);
                continue;
            }
            "--host" => &mut asked.host,
            "--connection" => &mut asked.connection,
            "--model" => &mut asked.model,
            "--effort" => &mut asked.effort,
            "--item" => &mut asked.item,
            other if other != INPUT && other.starts_with('-') => {
                return Err(format!("unknown argument: {other}"));
            }
            word => {
                words.push(word.to_owned());
                continue;
            }
        };
        rest.next()
            .ok_or_else(|| format!("{a} needs a value"))?
            .clone_into(into);
    }
    if asked.host.is_empty() {
        return Err("--host is required: ns hosts shows who can answer".to_owned());
    }
    asked.question = words.join(" ");
    Ok(Some(Args { project, asked }))
}

/// The question, read from the input when that is where it is.
fn worded(mut asked: Asked) -> Result<Asked, String> {
    if asked.question == INPUT {
        asked.question.clear();
        std::io::stdin()
            .read_to_string(&mut asked.question)
            .map_err(|e| format!("the question was not read: {e}"))?;
    }
    if asked.question.trim().is_empty() {
        return Err("there is no question".to_owned());
    }
    Ok(asked)
}

/// The shift this command is run from, where there is one at work.
fn shift_here(args: &Args) -> Option<Site> {
    let workspace = workspace_root(&args.project).ok()?;
    let named = crate::system::env::var("NIGHTSHIFT_SHIFT").ok();
    let site = Site::open(&workspace, named.filter(|name| !name.is_empty())).ok()?;
    if site.selected_shift().is_some() {
        return Some(site).filter(Site::is_live);
    }
    let (_, session) = host_adapter::conversation_here()?;
    site.of_conversation(&session)
}

pub fn run(raw: &[String]) -> u8 {
    let args = match parse(raw) {
        Ok(Some(args)) => args,
        Ok(None) => {
            print!("{USAGE}");
            return 0;
        }
        Err(why) => {
            eprintln!("{NAME}: {why}");
            return WRONG;
        }
    };
    let site = shift_here(&args);
    let dir = match crate::system::env::current_dir() {
        Ok(dir) => dir,
        Err(e) => {
            eprintln!("{NAME}: the folder this runs in was not read: {e}");
            return 1;
        }
    };
    let answer = worded(args.asked).and_then(|asked| question::ask(site.as_ref(), &dir, &asked));
    match answer {
        Ok(answer) => {
            println!("{answer}");
            0
        }
        Err(why) => {
            eprintln!("{NAME}: {why}");
            1
        }
    }
}
