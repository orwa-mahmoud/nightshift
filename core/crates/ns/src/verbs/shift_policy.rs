//! `ns shift-policy`: read and write the three policy files, and print the one resolved view.

use std::fs;
use std::path::PathBuf;

use nightshift_domain::policy::ShiftPolicy;
use nightshift_infra::site::Site;
use nightshift_infra::workspace::{workspace_root, LINK_FILE};

const USAGE: &str = include_str!("../../usage/shift-policy.txt");

const SUBCOMMANDS: &[&str] = &[
    "get",
    "set",
    "defaults-get",
    "defaults-set",
    "resolve",
    "migrate",
    "archive",
];

fn usage() -> u8 {
    eprint!("{USAGE}");
    1
}

fn die(message: &str, code: u8) -> u8 {
    eprintln!("shift-policy: {message}");
    code
}

/// The parsed command line.
#[derive(Default)]
struct Args {
    project: Option<PathBuf>,
    command: Option<String>,
}

fn parse(args: &[String]) -> Result<Args, u8> {
    let mut parsed = Args::default();
    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        match arg {
            "--project"
            | "--from-json"
            | "--verificationProfile"
            | "--hours"
            | "--toolingPolicy"
            | "--execution" => {
                let Some(value) = args.get(i + 1) else {
                    return Err(usage());
                };
                if arg == "--project" {
                    parsed.project = Some(PathBuf::from(value));
                }
                i += 2;
            }
            "--json" | "--table" | "--dry-run" => i += 1,
            "-h" | "--help" => return Err(usage()),
            command if SUBCOMMANDS.contains(&command) => {
                if parsed.command.is_some() {
                    return Err(usage());
                }
                parsed.command = Some(command.to_owned());
                i += 1;
            }
            other => {
                eprintln!("shift-policy: unknown argument: {other}");
                return Err(usage());
            }
        }
    }
    if parsed.command.is_none() {
        return Err(usage());
    }
    Ok(parsed)
}

pub fn run(args: &[String]) -> u8 {
    let parsed = match parse(args) {
        Ok(parsed) => parsed,
        Err(code) => return code,
    };
    let project = parsed.project.unwrap_or_else(super::default_project);
    let Ok(host) = fs::canonicalize(&project) else {
        return die(&format!("cannot cd to {}", project.display()), 1);
    };
    let mut workspace = host.clone();
    if fs::symlink_metadata(host.join(LINK_FILE)).is_ok() {
        match workspace_root(&host) {
            Ok(root) => workspace = root,
            Err(_) => {
                return die(
                    "invalid .nightshift-link — Nightshift will not guess a workspace",
                    2,
                )
            }
        }
    }
    let site = match Site::open(&workspace, super::named_run()) {
        Ok(site) => site,
        Err(error) => return die(&error.to_string(), 2),
    };
    match parsed.command.as_deref() {
        Some("get") => get(&site),
        _ => die("this subcommand is not available in the native core yet", 2),
    }
}

fn get(site: &Site) -> u8 {
    let text = site
        .path("shift-policy")
        .and_then(|p| fs::read_to_string(p).ok());
    match ShiftPolicy::read(text.as_deref()) {
        ShiftPolicy::Absent => {
            println!("{{}}");
            3
        }
        ShiftPolicy::Malformed(reason) => die(&format!("invalid shift-policy.json: {reason}"), 2),
        ShiftPolicy::Ok(snapshot) => {
            println!("{}", snapshot.canonical());
            0
        }
    }
}
