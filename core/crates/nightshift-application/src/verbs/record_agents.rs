//! `ns record-agents`: put agents that a script ran on the shift's record.

use std::path::PathBuf;

use nightshift_domain::shift_records::Tokens;

use crate::crew::helpers::{self, Told};
use crate::host::hosts;
use crate::system::clock;
use crate::system::env;

const NAME: &str = "record-agents";
const USAGE: &str = include_str!("../../usage/record-agents.txt");
const WRONG: u8 = 2;

struct Args {
    project: PathBuf,
    host: String,
    model: String,
    item: String,
    task: String,
    agents: u64,
    from: i64,
    to: i64,
    working: Option<u64>,
    usage: Option<Tokens>,
}

fn count(flag: &str, text: &str) -> Result<u64, String> {
    text.parse()
        .map_err(|_| format!("{flag} takes a whole number, not {text}"))
}

fn moment(flag: &str, text: &str) -> Result<i64, String> {
    clock::parse_moment(text).map_err(|why| format!("{flag}: {why}"))
}

/// The arguments; `None` when help was asked for.
fn parse(raw: &[String]) -> Result<Option<Args>, String> {
    let mut project = super::default_project();
    let (mut host, mut model, mut item) = (String::new(), String::new(), String::new());
    let (mut agents, mut from, mut to, mut working, mut usage) = (1, None, None, None, None);
    let mut words: Vec<&str> = Vec::new();
    let mut rest = raw.iter();
    while let Some(flag) = rest.next() {
        if matches!(flag.as_str(), "-h" | "--help") {
            return Ok(None);
        }
        if !flag.starts_with('-') {
            words.push(flag);
            continue;
        }
        let given = rest
            .next()
            .ok_or_else(|| format!("{flag} needs a value"))?
            .as_str();
        match flag.as_str() {
            "--project" => project = PathBuf::from(given),
            "--host" => given.clone_into(&mut host),
            "--model" => given.clone_into(&mut model),
            "--item" => given.clone_into(&mut item),
            "--agents" => agents = count(flag, given)?,
            "--worked" => working = Some(count(flag, given)?),
            "--from" => from = Some(moment(flag, given)?),
            "--to" => to = Some(moment(flag, given)?),
            "--usage" => {
                let read = Tokens::read(given)
                    .ok_or_else(|| format!("--usage takes figures as --help shows: {given}"))?;
                usage = Some(read);
            }
            _ => return Err(format!("unknown argument: {flag}")),
        }
    }
    if !hosts::known(&host) {
        return Err(hosts::no_host(&host));
    }
    if agents == 0 {
        return Err("--agents is at least 1".to_owned());
    }
    let from = from.ok_or("--from is required: when the first of them began")?;
    let to = to.unwrap_or_else(clock::epoch_now);
    if to < from {
        return Err("--to is before --from".to_owned());
    }
    let task = words.join(" ");
    if task.trim().is_empty() {
        return Err("say in a few words what they did".to_owned());
    }
    Ok(Some(Args {
        project,
        host,
        model,
        item,
        task,
        agents,
        from,
        to,
        working,
        usage,
    }))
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
    let Some(site) = super::shift_here(&args.project) else {
        eprintln!("{NAME}: no shift is known here: name it in NIGHTSHIFT_SHIFT");
        return 1;
    };
    let told = Told {
        host: &args.host,
        model: &args.model,
        item: &args.item,
        task: &args.task,
        agents: args.agents,
        from: args.from,
        to: args.to,
        working: args.working,
        usage: args.usage,
        pid: env::process_id(),
    };
    match helpers::told(&site, &told) {
        Ok(key) => {
            println!("{key}");
            0
        }
        Err(e) => {
            eprintln!("{NAME}: the agents were not recorded: {e}");
            1
        }
    }
}
