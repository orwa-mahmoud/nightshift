//! The agents on the person's computer: what `ns hosts` reports about each CLI, the Nightshift
//! plugin in each, and the API keys the person gives them. A key lives in the system keychain and
//! leaves it only as the environment of that agent's own CLI.

use std::time::Duration;

use serde_json::{json, Value};

use nightshift_domain::agent_facts::{self, Facts};

use super::contract::{text, value, values};
use super::verbs;

/// Where every agent installs the plugin from.
const MARKETPLACE_SOURCE: &str = "orwa-mahmoud/nightshift";
/// How long one plugin command may take.
const COMMAND_TIMEOUT: Duration = Duration::from_secs(120);
/// The most of a plugin command's output the app reads.
const OUTPUT_LIMIT: usize = 8 * 1024 * 1024;
/// How a plugin whose `ns hosts` prints only the whole table refuses a host name.
const REFUSED_ARGUMENT: &str = "hosts: unknown argument";
/// The shortest and longest key, which is one line of printable text with no spaces.
const KEY_LENGTH: std::ops::RangeInclusive<usize> = 8..=512;

/// The agents the app knows.
#[must_use]
pub fn hosts() -> Vec<&'static str> {
    values("CHAT_HOSTS")
}

/// The variable `host`'s CLI reads its API key from, as its own documentation names it.
#[must_use]
pub fn key_variable(host: &str) -> Option<&'static str> {
    hosts()
        .contains(&host)
        .then(|| value("AGENT_GUIDES", &format!("{host}.keyVariable")))
        .filter(|v| !v.is_empty())
}

/// The environment `host`'s CLI starts with: its own key, when one is saved, and nothing else. A
/// keychain that cannot be read is reported and gives no key.
#[must_use]
pub fn environment_for(host: &str) -> Vec<(String, String)> {
    let Some(variable) = key_variable(host) else {
        return Vec::new();
    };
    if nightshift_infra::keychain::available().is_err() {
        return Vec::new();
    }
    match nightshift_infra::keychain::read(host) {
        Ok(Some(key)) => vec![(variable.to_owned(), key)],
        Ok(None) => Vec::new(),
        Err(e) => {
            eprintln!("ns ui: {e}; {host} starts without a saved key");
            Vec::new()
        }
    }
}

/// Why an agents request did not do what was asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AgentError {
    /// In words a person reads.
    Invalid(String),
    /// A command or a record failed.
    Failed(String),
}

fn known(host: &str) -> Result<&'static str, AgentError> {
    hosts()
        .into_iter()
        .find(|h| *h == host)
        .ok_or_else(|| AgentError::Invalid(format!("no agent called {host}")))
}

/// Which agents there are, and whether a keychain answers.
#[must_use]
pub fn overview() -> Value {
    json!({ "hosts": hosts(), "keychainAvailable": nightshift_infra::keychain::available().is_ok() })
}

/// `ns hosts <host>`, read; `None` without the plugin, whose `ns hosts` is not there yet.
fn facts(host: &str) -> Result<Option<Facts>, AgentError> {
    let home = nightshift_infra::paths::home().unwrap_or_default();
    let find = |stdout: &str| {
        agent_facts::parse(stdout)
            .into_iter()
            .find(|f| f.host == host)
    };
    match verbs::run(&home, &["hosts".to_owned(), host.to_owned()], &[]) {
        Err(verbs::VerbError::PluginMissing) => Ok(None),
        Err(e) => Err(AgentError::Failed(format!("{e:?}"))),
        Ok(ran) if ran.code == Some(0) => Ok(find(&ran.stdout)),
        Ok(ran) if ran.stderr.contains(REFUSED_ARGUMENT) => {
            let whole = verbs::run_accepted(&home, &["hosts".to_owned()], &[], |c| c == 0)
                .map_err(|e| AgentError::Failed(format!("{e:?}")))?;
            Ok(find(&whole))
        }
        Ok(ran) => Err(AgentError::Failed(format!(
            "ns hosts {host} refused: {}",
            ran.stderr.trim()
        ))),
    }
}

/// The plugin copy `host` has installed, and its version.
fn plugin_of(host: &str) -> (bool, Option<String>) {
    match nightshift_infra::installs::current(host) {
        Some(root) => {
            let v = nightshift_infra::plugin::version(&root, Some(host));
            (true, (v != "unknown").then_some(v))
        }
        None => (false, None),
    }
}

fn plugin_id() -> String {
    format!(
        "{}@{}",
        value("NIGHTSHIFT_PLUGIN", "name"),
        value("NIGHTSHIFT_PLUGIN", "marketplace")
    )
}

/// Each agent's own commands for installing and updating the plugin; none where only its app can.
fn plugin_commands(host: &str, update: bool) -> Option<(&'static str, Vec<Vec<String>>)> {
    let id = plugin_id();
    let words = |parts: &[&str]| parts.iter().map(|&p| p.to_owned()).collect::<Vec<_>>();
    match (host, update) {
        ("claude", false) => Some((
            "claude",
            vec![
                words(&["plugin", "marketplace", "add", MARKETPLACE_SOURCE]),
                words(&["plugin", "install", &id]),
            ],
        )),
        ("claude", true) => Some(("claude", vec![words(&["plugin", "update", &id])])),
        ("codex", false) => Some((
            "codex",
            vec![
                words(&["plugin", "marketplace", "add", MARKETPLACE_SOURCE]),
                words(&["plugin", "add", &id]),
            ],
        )),
        ("codex", true) => Some((
            "codex",
            vec![
                words(&["plugin", "marketplace", "upgrade"]),
                words(&["plugin", "add", &id]),
            ],
        )),
        _ => None,
    }
}

/// One agent: its CLI, how it is connected, its models, and its plugin.
///
/// # Errors
/// No such agent, or `ns hosts` fails.
pub fn agent(host: &str) -> Result<Value, AgentError> {
    let host = known(host)?;
    let fact = facts(host)?;
    let (installed, version) = plugin_of(host);
    let keychain = nightshift_infra::keychain::available().is_ok();
    let has_key = keychain && matches!(nightshift_infra::keychain::read(host), Ok(Some(_)));
    let signed_in = fact.as_ref().map_or_else(
        || value("SIGN_IN_STATES", "unknown").to_owned(),
        |f| f.signed_in.clone(),
    );
    let connection = if has_key {
        value("CONNECTIONS", "apiKey")
    } else if signed_in == value("SIGN_IN_STATES", "yes") {
        value("CONNECTIONS", "subscription")
    } else {
        value("CONNECTIONS", "none")
    };
    let compatible = installed
        && version
            .as_deref()
            .is_some_and(|v| agent_facts::version_at_least(v, text("PLUGIN_COMPATIBLE_FROM")));
    Ok(json!({
        "host": host,
        "cli": fact.as_ref().map_or(host, |f| f.cli.as_str()),
        "installed": fact.as_ref().is_some_and(|f| f.installed),
        "version": fact.as_ref().and_then(|f| f.version.clone()),
        "signedIn": signed_in,
        "connection": connection,
        "models": fact.as_ref().map_or_default(|f| f.models.clone()),
        "plugin": { "installed": installed, "version": version, "compatible": compatible, "installable": plugin_commands(host, false).is_some() },
        "takesApiKey": key_variable(host).is_some(),
        "guideUrl": value("AGENT_GUIDES", &format!("{host}.guideUrl")),
    }))
}

/// Install the plugin into `host` with its own commands, or update the copy it has.
///
/// # Errors
/// No such agent, one the app cannot install into, or a command that fails.
pub fn install_plugin(host: &str) -> Result<Value, AgentError> {
    let host = known(host)?;
    let (installed, _) = plugin_of(host);
    let (cli, commands) = plugin_commands(host, installed).ok_or_else(|| {
        AgentError::Invalid(format!(
            "the app cannot install the plugin into {host}; follow its guide"
        ))
    })?;
    for args in commands {
        let mut cmd = std::process::Command::new(cli);
        cmd.args(&args);
        let done = nightshift_infra::process::run_bounded(cmd, COMMAND_TIMEOUT, OUTPUT_LIMIT)
            .map_err(|e| {
                AgentError::Failed(format!("{cli} {} could not start: {e}", args.join(" ")))
            })?;
        if done.code != Some(0) {
            return Err(AgentError::Failed(format!(
                "{cli} {} failed: {}",
                args.join(" "),
                String::from_utf8_lossy(&done.stderr).trim()
            )));
        }
    }
    agent(host)
}

/// Keep `key` as `host`'s API key.
///
/// # Errors
/// No such agent, one that takes no key, no keychain, a key that is not one line of printable
/// text, or a keychain that refuses it.
pub fn save_key(host: &str, key: &str) -> Result<Value, AgentError> {
    let host = known(host)?;
    if key_variable(host).is_none() {
        return Err(AgentError::Invalid(format!(
            "{host} does not take an API key through the app"
        )));
    }
    if nightshift_infra::keychain::available().is_err() {
        return Err(AgentError::Invalid(
            "the computer the app runs on has no keychain it can use, so it cannot keep an API key"
                .into(),
        ));
    }
    let key = key.trim();
    if !KEY_LENGTH.contains(&key.len()) || !key.bytes().all(|b| (0x21..=0x7e).contains(&b)) {
        return Err(AgentError::Invalid(
            "an API key is one line of 8 to 512 characters with no spaces".into(),
        ));
    }
    nightshift_infra::keychain::save(host, key).map_err(AgentError::Failed)?;
    agent(host)
}

/// Remove `host`'s saved API key.
///
/// # Errors
/// No such agent, or a keychain that refuses.
pub fn remove_key(host: &str) -> Result<Value, AgentError> {
    let host = known(host)?;
    if nightshift_infra::keychain::available().is_ok() {
        nightshift_infra::keychain::remove(host).map_err(AgentError::Failed)?;
    }
    agent(host)
}
