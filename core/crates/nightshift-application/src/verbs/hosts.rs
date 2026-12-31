//! `ns hosts`: which host CLIs are installed and the models they offer, and the agents a project adds.

use std::fmt::Write as _;

use crate::crew::cast;
use crate::crew::worker;
use crate::host::hosts::{names, no_host};
use crate::system::process::on_path;
use nightshift_domain::agent_identity::Config;
use serde_json::{json, Value};

use crate::app::agents::AgentError;
use crate::at_once;
use crate::host_registry::report;
use crate::project::site::Site;
use crate::project::workspace::workspace_root;

const USAGE: &str = include_str!("../../usage/hosts.txt");

/// One host's facts as `ns hosts --json` prints them: the probes, the connections with their
/// models, what the host offers and the Nightshift copy in it.
fn facts(host: &str, config: &Config) -> Option<Value> {
    let mut facts = report(host, config, false)?;
    let found = crate::installed::installs::integration(host);
    facts["plugin"] = json!({
        "state": found.key(),
        "root": found.root().map(|r| r.display().to_string()),
        "version": found
            .root()
            .map(|r| crate::installed::plugin::version(r, Some(host)))
            .filter(|v| v != "unknown"),
    });
    Some(facts)
}

/// One host's block, as `ns hosts` prints it.
fn block(facts: &Value) -> String {
    let text = |key: &str| facts[key].as_str().unwrap_or_default();
    let installed = facts["installed"] == json!(true);
    let mut out = format!("host {}\ncli {}\n", text("host"), text("cli"));
    match facts["path"].as_str() {
        Some(path) => put!(out, "path {path}\n"),
        None => out.push_str("path\n"),
    }
    if installed {
        out.push_str("installed yes\n");
        match facts["version"].as_str() {
            Some(version) => put!(out, "version {version}\n"),
            None => out.push_str("version\n"),
        }
        put!(out, "signed-in {}\n", text("signedIn"));
    } else {
        out.push_str("installed not installed\nversion\nsigned-in\n");
        if let Some(found) = facts["instead"].as_str() {
            put!(out, "found {found}\n");
        }
    }
    if let Some(warning) = facts["warning"].as_str().filter(|w| !w.is_empty()) {
        put!(out, "warning {warning}\n");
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

/// The full name behind a model's short id, as its line ends with it; empty when the host gave none.
fn full_name(model: &Value) -> String {
    model["fullName"]
        .as_str()
        .map_or_default(|name| format!(" full-name {name}"))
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
            "model {}{}{}\n",
            model["id"].as_str().unwrap_or_default(),
            marked_default(model["default"] == json!(true)),
            full_name(model)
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
    ("shift", "worker"),
    ("schedule", "schedule"),
];

pub fn run(args: &[String]) -> u8 {
    if let Some(at) = args.iter().position(|a| a == PROGRAM) {
        return name_program(&args[..at], &args[at + 1..]);
    }
    let json = args.iter().any(|a| a == "--json");
    let named: Vec<&String> = args.iter().filter(|a| *a != "--json").collect();
    let config = crate::crew::agents_config::read_or_empty();
    if let Some(first) = named.first() {
        if matches!(first.as_str(), "-h" | "--help") {
            print!("{USAGE}");
            return 1;
        }
        if let Some(extra) = named.get(1) {
            eprintln!("hosts: takes one agent at most, got {first} and {extra}");
            return 1;
        }
        if first.starts_with('-') {
            eprintln!("hosts: unknown argument: {first}");
            return 1;
        }
        return one(first, &config, json);
    }
    // Each answer waits for the host's own program.
    let all: Vec<Value> = at_once::each(&names(), |host| facts(host, &config))
        .into_iter()
        .flatten()
        .collect();
    if json {
        println!("{}", Value::Array(all));
        return 0;
    }
    let blocks: Vec<String> = all.iter().map(block).collect();
    print!("{}", blocks.join("\n"));
    let added = project_site().map_or_default(|site| added_to(&site));
    if !added.is_empty() {
        println!();
    }
    for agent in &added {
        print!("{}", agent.block());
    }
    0
}

/// The flag that names the program that is a host's CLI.
const PROGRAM: &str = "--program";

/// Keeps the full path of a host's CLI, or has it looked up on `PATH` again when the path is empty,
/// then prints the host as it now stands.
fn name_program(host: &[String], path: &[String]) -> u8 {
    let ([host], [path]) = (host, path) else {
        eprintln!("hosts: {PROGRAM} takes one agent before it and one full path after it");
        return 1;
    };
    match crate::app::agents::set_program(host, Some(path)) {
        Ok(_) => one(host, &crate::crew::agents_config::read_or_empty(), false),
        Err(AgentError::Invalid(_, why) | AgentError::Failed(why)) => {
            eprintln!("hosts: {why}");
            1
        }
    }
}

/// Prints the one agent `name`: a host, or an agent the project adds.
fn one(name: &str, config: &Config, json: bool) -> u8 {
    if let Some(facts) = facts(name, config) {
        if json {
            println!("{facts}");
        } else {
            print!("{}", block(&facts));
        }
        return 0;
    }
    let site = project_site();
    let added = site.as_ref().map_or_default(added_to);
    if let Some(agent) = added.iter().find(|agent| agent.name == name) {
        if json {
            println!("{}", agent.facts());
        } else {
            print!("{}", agent.block());
        }
        return 0;
    }
    let why = site.and_then(|site| cast::no_agent(&site, name));
    eprintln!("hosts: {}", why.unwrap_or_else(|| no_host(name)));
    1
}

/// The project the command is run in; `None` outside one.
fn project_site() -> Option<Site> {
    let workspace = workspace_root(&super::host_project()).ok()?;
    Site::open(&workspace, super::named_shift()).ok()
}

/// An agent CLI that a project's rules add.
struct Added {
    name: String,
    /// The program its command starts with.
    program: String,
    installed: bool,
}

impl Added {
    /// Its block, as `ns hosts` prints it.
    fn block(&self) -> String {
        let Self { name, program, .. } = self;
        let installed = if self.installed {
            "yes"
        } else {
            "not installed"
        };
        format!("custom {name}\ncommand {program}\ninstalled {installed}\n")
    }

    /// What `ns hosts --json` prints of it.
    fn facts(&self) -> Value {
        json!({ "custom": self.name, "command": self.program, "installed": self.installed })
    }
}

/// The agents that the rules of `site` add, in name order.
fn added_to(site: &Site) -> Vec<Added> {
    let Some(rules) = worker::custom_rules(site) else {
        return Vec::new();
    };
    let added = |name: String| {
        let command = rules
            .get_in(
                nightshift_domain::rules::AGENTS_BLOCK,
                &format!("custom.{name}.command"),
            )
            .unwrap_or_default();
        let program = command
            .split(char::is_whitespace)
            .next()
            .unwrap_or_default()
            .to_owned();
        Added {
            installed: on_path(&program).is_some(),
            name,
            program,
        }
    };
    worker::custom_names(&rules)
        .into_iter()
        .map(added)
        .collect()
}
