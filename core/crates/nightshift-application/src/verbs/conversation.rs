//! `ns conversation`: how to open the conversation a shared record names by its label, read from
//! what this computer keeps of it. Exit 0 printed, 1 not known on this computer, 2 usage; `--json`
//! answers an unknown one with no agents.

use crate::system::fs::OnDisk as _;
use std::path::{Path, PathBuf};

use crate::host::conversations::{self, Conversation};
use crate::host::hosts;
use crate::project::site::Site;
use crate::project::workspace::workspace_root;
use serde_json::{json, Value};

use crate::host_registry::title;

const USAGE: &str = include_str!("../../usage/conversation.txt");

struct Args {
    label: String,
    project: PathBuf,
    json: bool,
}

fn parse(args: &[String]) -> Result<Args, String> {
    let mut a = Args {
        label: String::new(),
        project: super::host_project(),
        json: false,
    };
    let mut words = args.iter();
    while let Some(word) = words.next() {
        match word.as_str() {
            "--json" => a.json = true,
            "--project" => {
                a.project = words.next().ok_or("--project needs a value")?.into();
            }
            w if a.label.is_empty() && !w.starts_with("--") => w.clone_into(&mut a.label),
            w => return Err(format!("unknown argument: {w}")),
        }
    }
    if a.label.is_empty() {
        return Err("a label is required".to_owned());
    }
    Ok(a)
}

/// One agent's ways to open a conversation.
struct Way {
    host: String,
    ways: Vec<String>,
}

/// The ways to open `c`: its own agent's, or every agent's when no record says whose it is.
fn ways(c: &Conversation, workspace: &Path) -> Vec<Way> {
    let agents = if c.host.is_empty() {
        hosts::names()
    } else {
        vec![c.host.as_str()]
    };
    agents
        .into_iter()
        .map(|host| Way {
            host: host.to_owned(),
            ways: hosts::open_conversation(host, &c.id, workspace),
        })
        .filter(|w| !w.ways.is_empty())
        .collect()
}

fn as_json(label: &str, all: &[Way]) -> Value {
    let ways: Vec<Value> = all
        .iter()
        .map(|w| json!({ "host": w.host, "title": title(&w.host), "ways": w.ways }))
        .collect();
    json!({ "label": label, "agents": ways })
}

/// `ns conversation [--project DIR] [--json] LABEL`.
pub fn run(args: &[String]) -> u8 {
    if args.iter().any(|a| a == "-h" || a == "--help") {
        print!("{}", super::help(USAGE));
        return 2;
    }
    let a = match parse(args) {
        Ok(a) => a,
        Err(why) => {
            eprintln!("conversation: {why}");
            return 2;
        }
    };
    let workspace = match workspace_root(&a.project) {
        Ok(root) => root,
        Err(e) => {
            eprintln!("conversation: {e}");
            return 1;
        }
    };
    let site = Site::open(&workspace, None)
        .ok()
        .filter(|s| s.state().root().holds_folder());
    let Some(site) = site else {
        eprintln!(
            "conversation: no Nightshift project at {}",
            a.project.display()
        );
        return 1;
    };
    let all: Vec<Way> = conversations::named(&site, &a.label)
        .iter()
        .flat_map(|c| ways(c, site.workspace()))
        .collect();
    if a.json {
        println!("{}", as_json(&a.label, &all));
        return 0;
    }
    if all.is_empty() {
        eprintln!(
            "conversation: this computer does not know the conversation {}: it can be opened only on the computer it ran on",
            a.label
        );
        return 1;
    }
    let several = all.len() > 1;
    for w in &all {
        if several {
            println!("{}", title(&w.host));
        }
        for way in &w.ways {
            println!("{way}");
        }
    }
    0
}
