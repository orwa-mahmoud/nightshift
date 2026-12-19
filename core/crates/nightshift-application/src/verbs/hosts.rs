//! `ns hosts`: which host CLIs are installed, and the models they offer.

use std::fmt::Write as _;

use nightshift_domain::agent_identity::Config;
use nightshift_infra::decisions::ParkNotice;
use nightshift_infra::hosts::{names, on_path};
use serde_json::{json, Value};

use crate::host_registry::report;
use nightshift_infra::rules_loader::{load, Strictness};
use nightshift_infra::site::Site;
use nightshift_infra::workspace::workspace_root;

const USAGE: &str = include_str!("../../usage/hosts.txt");

/// One host's facts as `ns hosts --json` prints them: the probes, the connections with their
/// models, what the host offers and the Nightshift copy in it.
fn facts(host: &str, config: &Config) -> Option<Value> {
    let mut facts = report(host, config, false)?;
    let found = nightshift_infra::installs::integration(host);
    facts["plugin"] = json!({
        "state": found.key(),
        "root": found.root().map(|r| r.display().to_string()),
        "version": found
            .root()
            .map(|r| nightshift_infra::plugin::version(r, Some(host)))
            .filter(|v| v != "unknown"),
    });
    Some(facts)
}

/// One host's block, as `ns hosts` prints it.
fn block(facts: &Value) -> String {
    let text = |key: &str| facts[key].as_str().unwrap_or_default();
    let installed = facts["installed"] == json!(true);
    let mut out = format!("host {}\ncli {}\n", text("host"), text("cli"));
    if installed {
        out.push_str("installed yes\n");
        match facts["version"].as_str() {
            Some(version) => put!(out, "version {version}\n"),
            None => out.push_str("version\n"),
        }
        put!(out, "signed-in {}\n", text("signedIn"));
    } else {
        out.push_str("installed not installed\nversion\nsigned-in\n");
    }
    let empty = Vec::new();
    let connections = facts["connections"].as_array().unwrap_or(&empty);
    for connection in connections {
        put!(
            out,
            "connection {} {}{}\n",
            connection["id"].as_str().unwrap_or_default(),
            connection["kind"].as_str().unwrap_or_default(),
            marked_default(connection["id"] == facts["defaultConnection"])
        );
    }
    push_plugin(&mut out, &facts["plugin"]);
    let offered: Vec<&str> = OFFERS
        .iter()
        .filter(|(key, _)| facts["capabilities"][key] == json!(true))
        .map(|(_, word)| *word)
        .collect();
    put!(out, "offers {}\n", offered.join(" ").trim());
    let models = connections
        .iter()
        .find(|c| c["id"] == facts["defaultConnection"])
        .and_then(|c| c["models"].as_array())
        .unwrap_or(&empty);
    push_models(&mut out, models, installed);
    out
}

/// The word that marks an entry as the default one, when it is.
fn marked_default(is_default: bool) -> &'static str {
    if is_default {
        " default"
    } else {
        ""
    }
}

/// Adds the plugin's line: its state, and its version when it has one.
fn push_plugin(out: &mut String, plugin: &Value) {
    let state = plugin["state"].as_str().unwrap_or_default();
    match plugin["version"].as_str() {
        Some(version) => put!(out, "plugin {state} {version}\n"),
        None => put!(out, "plugin {state}\n"),
    }
}

/// Adds a line for each model of the default connection; with none, the host's own default
/// when it is installed.
fn push_models(out: &mut String, models: &[Value], installed: bool) {
    for model in models {
        put!(
            out,
            "model {}{}\n",
            model["id"].as_str().unwrap_or_default(),
            marked_default(model["default"] == json!(true))
        );
    }
    if models.is_empty() {
        out.push_str(if installed {
            "model default\n"
        } else {
            "model\n"
        });
    }
}

/// The capabilities an `offers` line names, by their key in the facts.
const OFFERS: [(&str, &str); 3] = [
    ("chat", "chat"),
    ("worker", "worker"),
    ("schedule", "schedule"),
];

pub fn run(args: &[String]) -> u8 {
    let json = args.iter().any(|a| a == "--json");
    let named: Vec<&String> = args.iter().filter(|a| *a != "--json").collect();
    let config = nightshift_infra::agents_config::read_or_empty();
    if let Some(first) = named.first() {
        if matches!(first.as_str(), "-h" | "--help") {
            print!("{USAGE}");
            return 1;
        }
        if named.len() == 1 {
            if let Some(facts) = facts(first, &config) {
                if json {
                    println!("{facts}");
                } else {
                    print!("{}", block(&facts));
                }
                return 0;
            }
        }
        eprintln!("hosts: unknown argument: {first}");
        return 1;
    }
    let all: Vec<Value> = names()
        .iter()
        .filter_map(|host| facts(host, &config))
        .collect();
    if json {
        println!("{}", Value::Array(all));
        return 0;
    }
    let blocks: Vec<String> = all.iter().map(block).collect();
    print!("{}", blocks.join("\n"));
    print!("{}", custom_report());
    0
}

/// One block per custom worker the workspace's rules name, after the host blocks.
fn custom_report() -> String {
    let project = super::host_project();
    let Ok(workspace) = workspace_root(&project) else {
        return String::new();
    };
    let Ok(site) = Site::open(&workspace, super::named_shift()) else {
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
        .filter(|r| {
            r.p1 == nightshift_domain::rules::AGENTS_BLOCK
                && r.kind == nightshift_domain::rules::Kind::String
        })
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
            .get_in(
                nightshift_domain::rules::AGENTS_BLOCK,
                &format!("custom.{name}.command"),
            )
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
        put!(
            out,
            "custom {name}
command {bin}
installed {installed}
"
        );
    }
    out
}
