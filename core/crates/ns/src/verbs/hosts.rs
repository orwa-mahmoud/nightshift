//! `ns hosts`: which host CLIs are installed, and the models they offer.

use std::fmt::Write as _;

use nightshift_infra::decisions::ParkNotice;
use nightshift_infra::hosts::{known, names, on_path, report};
use nightshift_infra::rules_loader::{load, Strictness};
use nightshift_infra::site::Site;
use nightshift_infra::workspace::workspace_root;

const USAGE: &str = include_str!("../../usage/hosts.txt");

pub fn run(args: &[String]) -> u8 {
    if let Some(first) = args.first() {
        if matches!(first.as_str(), "-h" | "--help") {
            print!("{USAGE}");
            return 1;
        }
        if args.len() == 1 && known(first) {
            print!("{}", report(first));
            return 0;
        }
        eprintln!("hosts: unknown argument: {first}");
        return 1;
    }
    let blocks: Vec<String> = names().iter().map(|host| report(host)).collect();
    print!("{}", blocks.join("\n"));
    print!("{}", custom_report());
    0
}

/// One block per custom worker the workspace's rules name, after the host blocks.
fn custom_report() -> String {
    let project = [
        "CLAUDE_PROJECT_DIR",
        "CODEX_PROJECT_DIR",
        "CURSOR_PROJECT_DIR",
    ]
    .iter()
    .find_map(|name| std::env::var_os(name).filter(|v| !v.is_empty()))
    .map_or_else(
        || std::env::current_dir().unwrap_or_default(),
        std::path::PathBuf::from,
    );
    let Ok(workspace) = workspace_root(&project) else {
        return String::new();
    };
    let Ok(site) = Site::open(&workspace, super::named_run()) else {
        return String::new();
    };
    if !site
        .path("rules")
        .is_some_and(|f| nightshift_infra::state_dir::is_plain_file(&f))
    {
        return String::new();
    }
    let Ok(rules) = load(&site, Strictness::Lenient, &ParkNotice) else {
        return String::new();
    };
    let mut names: Vec<String> = rules
        .rows
        .iter()
        .filter(|r| r.p1 == "workers" && r.kind == nightshift_domain::rules::Kind::String)
        .filter_map(|r| {
            r.p2.strip_prefix("custom.")?
                .strip_suffix(".command")
                .map(str::to_owned)
        })
        .filter(|n| {
            !n.is_empty()
                && n.bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        })
        .collect();
    names.sort();
    names.dedup();
    let mut out = String::new();
    for (i, name) in names.iter().enumerate() {
        if i == 0 {
            out.push('\n');
        }
        let command = rules
            .get_in("workers", &format!("custom.{name}.command"))
            .unwrap_or_default();
        let bin = command
            .split(char::is_whitespace)
            .next()
            .unwrap_or_default();
        let installed = if on_path(bin).is_some() {
            "yes"
        } else {
            "not installed"
        };
        let _ = write!(
            out,
            "custom {name}
command {bin}
installed {installed}
"
        );
    }
    out
}
