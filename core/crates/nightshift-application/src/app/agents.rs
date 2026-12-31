//! The agents on the person's computer: each host's CLI, the connections it reaches a provider
//! through, the models of each connection, what the host can do, and the Nightshift copy in it.
//! Each fact is found on its own. A connection's key lives in the system keychain and leaves it
//! only as the environment of that connection's own launches.

use crate::system::fs::OnDisk as _;
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, LazyLock, Mutex, PoisonError};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::crew::agents_config;
use crate::host::accounts;
use crate::host::host_adapter::HooksState;
use crate::host::hosts;
use crate::installed::installs::Integration;
use crate::system::keychain;
use nightshift_domain::agent_facts::version_at_least;
use nightshift_domain::agent_identity::{
    self as identity, Config, Connection, ConnectionNote, HostNote, Kind, ModelNote, Seat,
    SignInEntry, API_KEY, SIGN_IN,
};
use nightshift_domain::trial;
use nightshift_domain::worker_choice::launch_choice;

use super::contract::{text, value};
use crate::host_registry::{self, connections, report};

/// Where every agent installs the plugin from.
const MARKETPLACE_SOURCE: &str = "orwa-mahmoud/nightshift";
/// How long one plugin command may take.
const COMMAND_TIMEOUT: Duration = Duration::from_secs(120);
/// The most of a plugin command's output the app reads.
const OUTPUT_LIMIT: usize = 8 * 1024 * 1024;
/// The shortest and longest key, which is one line of printable text with no spaces.
const KEY_LENGTH: std::ops::RangeInclusive<usize> = 8..=512;

/// The agents the app knows: every registered host.
#[must_use]
pub fn hosts() -> Vec<&'static str> {
    hosts::names()
}

/// The variable `host`'s CLI reads its API key from, as its descriptor names it.
#[must_use]
pub fn key_variable(host: &str) -> Option<String> {
    hosts::field(host, "KEY_ENV").filter(|v| !v.is_empty())
}

/// Why an agents request did not do what was asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AgentError {
    /// The request cannot be done as asked: the reason by its name in the contract's
    /// `AGENT_REFUSALS`, and the same in English for logs and agents.
    Invalid(&'static str, String),
    /// A command or a record failed.
    Failed(String),
}

/// A refusal's reason by the name the contract gives it, so the page has words for each one.
fn refusal(key: &str) -> &'static str {
    super::contract::value("AGENT_REFUSALS", key)
}

fn known(host: &str) -> Result<&'static str, AgentError> {
    hosts()
        .into_iter()
        .find(|h| *h == host)
        .ok_or_else(|| AgentError::Invalid(refusal("unknownAgent"), hosts::no_host(host)))
}

fn config() -> Result<Config, AgentError> {
    agents_config::read().map_err(|why| AgentError::Invalid(refusal("config"), why))
}

/// The connection a seat on `host` that names none runs on: the one the person chose, else the
/// API-key connection when a key is saved for it, else the host's sign-in.
#[must_use]
pub fn default_connection(host: &str) -> String {
    default_in(host, &agents_config::read_or_empty())
}

/// [`default_connection`], as `config` says it.
fn default_in(host: &str, config: &Config) -> String {
    if let Some(chosen) = config.host(host).and_then(|n| n.default_connection.clone()) {
        return chosen;
    }
    let saved = key_variable(host).is_some()
        && keychain::available().is_ok()
        && matches!(keychain::read(host), Ok(Some(_)));
    if saved { API_KEY } else { SIGN_IN }.to_owned()
}

/// That `host` has no connection called `id`, and the ones it has.
fn no_connection(host: &str, id: &str, have: &[Connection]) -> String {
    let have: Vec<&str> = have.iter().map(|c| c.id.as_str()).collect();
    format!(
        "{} has no connection called {id}: its connections are {}",
        host_registry::title(host),
        have.join(", ")
    )
}

/// That `host` has a connection called `id`.
///
/// # Errors
/// It has none, and the ones it has.
pub fn has_connection(host: &str, id: &str) -> Result<(), String> {
    let all = connections(host, &agents_config::read()?);
    if all.iter().any(|c| c.id == id) {
        return Ok(());
    }
    Err(no_connection(host, id, &all))
}

/// The connection `id` of `host`, as `config` describes it.
fn connection_named(host: &str, id: &str, config: &Config) -> Result<Connection, AgentError> {
    let mut have = connections(host, config);
    match have.iter().position(|c| c.id == id) {
        Some(at) => Ok(have.swap_remove(at)),
        None => Err(AgentError::Invalid(
            refusal("unknownConnection"),
            no_connection(host, id, &have),
        )),
    }
}

/// The environment a launch on `host` through `connection` starts with: that connection's
/// settings and its key, and nothing of another connection. `None` is the host's default
/// connection.
///
/// # Errors
/// No such connection, or one that names a key variable and has no key saved, and what to do.
pub fn environment_for(
    host: &str,
    connection: Option<&str>,
) -> Result<Vec<(String, String)>, String> {
    let config = agents_config::read()?;
    let id = connection.map_or_else(|| default_connection(host), str::to_owned);
    let all = connections(host, &config);
    let Some(found) = all.iter().find(|c| c.id == id) else {
        return Err(no_connection(host, &id, &all));
    };
    let mut env = found.environment.clone();
    if let Some(variable) = &found.key_variable {
        let missing = || {
            format!(
                "the {id} connection of {} reads its key from {variable} and no key is saved for it: save one on the Agents page, or choose another connection",
                host_registry::title(host)
            )
        };
        keychain::available().map_err(|e| format!("{e}; {}", missing()))?;
        match keychain::read(&agents_config::key_account(host, &id))? {
            Some(key) => env.push((variable.clone(), key)),
            None => return Err(missing()),
        }
    }
    if found.kind != Kind::SignIn {
        env.extend(hosts::emptied(host, "KEEPS_SIGN_IN_ENV"));
    }
    env.extend(accounts::environment(host, &id, &config));
    Ok(env)
}

/// [`environment_for`] for a launch that becomes a shift's worker, with the connection named, so
/// the shift keeps it and its revivals run on it too.
///
/// # Errors
/// As [`environment_for`].
pub fn worker_environment(
    host: &str,
    connection: Option<&str>,
) -> Result<Vec<(String, String)>, String> {
    let mut env = environment_for(host, connection)?;
    let named = connection.map_or_else(|| default_connection(host), str::to_owned);
    env.push((crate::crew::worker::CONNECTION_ENV.to_owned(), named));
    Ok(env)
}

/// The runtime the app runs verbs through, found whatever each agent has installed.
fn runtime_json() -> Value {
    match super::plugin::runtime() {
        super::plugin::Runtime::Usable(found) => {
            let unsupported = found.unsupported();
            json!({
                "state": if unsupported.is_some() { "incompatible" } else { "usable" },
                "source": found.source.word(), "root": found.root.display().to_string(),
                "version": found.version,
                "detail": unsupported.as_ref().map(|why| &why.text),
                "words": unsupported.as_ref().map(|why| why.words.json()),
            })
        }
        super::plugin::Runtime::Unusable { source, root, why } => json!({
            "state": "unusable", "source": source.word(), "root": root.display().to_string(),
            "version": null, "detail": why.text, "words": why.words.json(),
        }),
        super::plugin::Runtime::Missing => json!({
            "state": "missing", "source": null, "root": null, "version": null, "detail": null,
        }),
    }
}

/// The connections of `note`'s host that were added before, known without asking the host.
fn remembered(note: &HostNote) -> Vec<&str> {
    let sign_in = (note.sign_in == Some(SignInEntry::Added)).then_some(SIGN_IN);
    let own = note.connections.iter().map(|(id, _)| id.as_str());
    sign_in
        .into_iter()
        .chain(own.filter(|id| *id != SIGN_IN))
        .collect()
}

/// What the person calls each connection they named, by the text a seat names it with.
fn labels(config: &Config) -> serde_json::Map<String, Value> {
    config
        .hosts
        .iter()
        .flat_map(|(host, note)| {
            let named = |(id, c): &(String, ConnectionNote)| {
                Some((format!("{host}/{id}"), json!(c.label.as_ref()?)))
            };
            note.connections
                .iter()
                .filter_map(named)
                .collect::<Vec<_>>()
        })
        .collect()
}

/// Which agents there are, the connections added before, whether a keychain answers, the app's own
/// runtime, and what a schedule that names no agent runs on.
#[must_use]
pub fn overview() -> Value {
    let (config, problem) = match agents_config::read() {
        Ok(c) => (c, None),
        Err(e) => (Config::default(), Some(e)),
    };
    json!({
        "hosts": hosts(),
        "titles": hosts().into_iter().map(|h| (h.to_owned(), json!(host_registry::title(h)))).collect::<serde_json::Map<String, Value>>(),
        "labels": labels(&config),
        "remembered": config.hosts.iter().map(|(h, note)| (h.clone(), json!(remembered(note)))).collect::<serde_json::Map<String, Value>>(),
        "keychainAvailable": keychain::available().is_ok(),
        "runtime": runtime_json(),
        "scheduleDefault": config.schedule_default.as_ref().map(Seat::text),
        "configProblem": problem,
    })
}

/// The lines of a descriptor's plugin commands: each command's arguments, with the marketplace
/// source and the plugin's id filled in.
fn plugin_commands(host: &str, update: bool) -> Vec<Vec<String>> {
    let id = format!(
        "{}@{}",
        value("NIGHTSHIFT_PLUGIN", "name"),
        value("NIGHTSHIFT_PLUGIN", "marketplace")
    );
    let field = if update {
        "PLUGIN_UPDATE"
    } else {
        "PLUGIN_INSTALL"
    };
    hosts::field(host, field)
        .unwrap_or_default()
        .split(" ; ")
        .map(|command| {
            command
                .split_whitespace()
                .map(|word| {
                    word.replace("@SOURCE@", MARKETPLACE_SOURCE)
                        .replace("@ID@", &id)
                })
                .collect::<Vec<_>>()
        })
        .filter(|words| !words.is_empty())
        .collect()
}

/// What `host` has of Nightshift, in the settings folder `account` when one is named: the copy,
/// whether its runtime can run, and its hooks.
fn plugin_json(host: &str, account: Option<&Path>) -> Value {
    let found = crate::installed::installs::integration_in(host, account);
    let version = found
        .root()
        .map(|root| crate::installed::plugin::version(root, Some(host)))
        .filter(|v| v != crate::installed::plugin::UNKNOWN_VERSION);
    let installed = matches!(found, Integration::Installed { .. });
    let compatible = installed
        && version
            .as_deref()
            .is_some_and(|v| version_at_least(v, text("PLUGIN_COMPATIBLE_FROM")));
    let (detail, verify) = match &found {
        Integration::Unusable { why, .. } => (Some(why.clone()), None),
        Integration::Unknown { verify } => (None, Some(verify.clone()).filter(|v| !v.is_empty())),
        _ => (None, None),
    };
    let hooks = match &found {
        Integration::Installed { root } => {
            crate::host::host_adapter::hooks_state_in(host, account, root)
        }
        Integration::SkillsOnly { .. } | Integration::Unusable { .. } | Integration::Absent => {
            HooksState::Off
        }
        Integration::Unknown { .. } => HooksState::Unknown,
    };
    json!({
        "state": found.key(),
        "installed": installed,
        "version": version,
        "compatible": compatible,
        "installable": !plugin_commands(host, false).is_empty(),
        "root": found.root().map(|r| r.display().to_string()),
        "detail": detail,
        "verify": verify,
        "hooks": hooks.key(),
        "hooksHint": hosts::field(host, "HOOKS_TRUST").filter(|h| !h.is_empty()),
    })
}

/// Each agent's last reading and when it finished, behind its own lock: callers that arrive while
/// an agent's CLI is being read wait for that reading and share it, and different agents never wait
/// on each other. A caller that arrives after a reading finished reads the agent again.
type Readings = Mutex<HashMap<String, Arc<Mutex<Option<(Instant, Value)>>>>>;
static READINGS: LazyLock<Readings> = LazyLock::new(Readings::default);

/// Drops every agent's last reading, after a change that the next reading must show.
pub fn forget_answers() {
    host_registry::forget_models();
    READINGS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clear();
}

/// The one place `host`'s CLI is read or tried from, so the app never runs two of them at once on
/// one saved sign-in.
fn slot(host: &str) -> Arc<Mutex<Option<(Instant, Value)>>> {
    Arc::clone(
        READINGS
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .entry(host.to_owned())
            .or_default(),
    )
}

/// One agent: its CLI, its connections and their models, what it offers, and its plugin. Callers
/// that ask while the same agent is being read share that reading.
///
/// # Errors
/// No such agent, or a configuration that cannot be read.
pub fn agent(host: &str) -> Result<Value, AgentError> {
    let arrived = crate::system::clock::instant();
    let slot = slot(host);
    let mut last = slot.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some((finished, answer)) = last.as_ref() {
        if *finished > arrived {
            return Ok(answer.clone());
        }
        // While its sign-in is open in the browser only that can change, and its CLI is left alone.
        if super::agent_sign_in::running(host) {
            let mut answer = answer.clone();
            mark_sign_ins(host, &mut answer);
            return Ok(answer);
        }
    }
    let answer = read_agent(host)?;
    *last = Some((crate::system::clock::instant(), answer.clone()));
    Ok(answer)
}

/// Whether `connection` is one of the person's connections of its host: a sign-in found on the
/// computer or added by the person, a key that is saved or was, and all they described themselves.
fn entry_of(agent: &Value, connection: &Value, note: Option<&HostNote>) -> &'static str {
    let id = connection["id"].as_str().unwrap_or_default();
    let added = if id == SIGN_IN {
        match note.and_then(|n| n.sign_in) {
            Some(SignInEntry::Added) => true,
            Some(SignInEntry::Removed) => return value("CONNECTION_ENTRIES", "removed"),
            None => {
                agent["installed"] == json!(true)
                    && agent["signedIn"] != json!(value("SIGN_IN_STATES", "no"))
            }
        }
    } else if id == API_KEY {
        connection["hasKey"] == json!(true) || note.is_some_and(|n| n.connection(id).is_some())
    } else {
        true
    };
    value("CONNECTION_ENTRIES", if added { "added" } else { "absent" })
}

/// Held over each reading and writing of the agents file, so two changes never lose one another.
static CONFIG: Mutex<()> = Mutex::new(());

/// Keep in the agents file that `host`'s sign-in, or the key saved for it, was found, so it stays one
/// of the person's connections when it stops working. What the person decided since is left alone.
fn remember_found(host: &str, sign_in: bool, api_key: bool) -> Result<(), AgentError> {
    let _alone = CONFIG.lock().unwrap_or_else(PoisonError::into_inner);
    let mut config = config()?;
    let known = config.host(host).cloned().unwrap_or_default();
    let new_sign_in = sign_in && known.sign_in.is_none();
    let new_key = api_key && known.connection(API_KEY).is_none();
    if !new_sign_in && !new_key {
        return Ok(());
    }
    let note = config.host_mut(host);
    if new_sign_in {
        note.sign_in = Some(SignInEntry::Added);
    }
    if new_key {
        note.connection_mut(API_KEY);
    }
    agents_config::write(&config).map_err(AgentError::Failed)
}

/// Mark which of `agent`'s connections are the person's, and remember those found just now.
fn mark_entries(host: &str, agent: &mut Value, note: Option<&HostNote>) {
    let entries: Vec<(String, &'static str)> = agent["connections"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|c| {
            let id = c["id"].as_str().unwrap_or_default().to_owned();
            (id, entry_of(agent, c, note))
        })
        .collect();
    let is_added = |id: &str| {
        entries
            .iter()
            .any(|(each, entry)| each == id && *entry == value("CONNECTION_ENTRIES", "added"))
    };
    if let Err(AgentError::Failed(why) | AgentError::Invalid(_, why)) =
        remember_found(host, is_added(SIGN_IN), is_added(API_KEY))
    {
        eprintln!("ns ui: the connections found for {host} are not remembered: {why}");
    }
    for (at, (id, entry)) in entries.iter().enumerate() {
        agent["connections"][at]["entry"] = json!(entry);
        agent["connections"][at]["lastTry"] = last_try(host, id);
    }
}

/// Say in `agent` how each sign-in started from the app stands: the host's own, and each account's.
fn mark_sign_ins(host: &str, agent: &mut Value) {
    agent["signingIn"] = super::agent_sign_in::standing(host, SIGN_IN);
    for each in agent["connections"].as_array_mut().into_iter().flatten() {
        if each["account"].is_object() {
            let id = each["id"].as_str().unwrap_or_default().to_owned();
            let account = &mut each["account"];
            account["signingIn"] = super::agent_sign_in::standing(host, &id);
            account["signInCommand"] = json!(accounts::sign_in_command(host, Some(&id)));
            account["terminalPrefix"] = json!(accounts::terminal_prefix(host, Some(&id)));
        }
    }
}

fn read_agent(host: &str) -> Result<Value, AgentError> {
    let host = known(host)?;
    let config = config()?;
    let mut agent = report(host, &config, true)
        .ok_or_else(|| AgentError::Invalid(refusal("unknownAgent"), hosts::no_host(host)))?;
    let default = agent["defaultConnection"]
        .as_str()
        .unwrap_or(SIGN_IN)
        .to_owned();
    let default_one = agent["connections"]
        .as_array()
        .and_then(|all| all.iter().find(|c| c["id"] == json!(default)));
    let default_has_key = default_one.is_some_and(|c| c["hasKey"] == json!(true));
    let is_key = default_one.is_some_and(|c| c["kind"] == json!(Kind::ApiKey.key()));
    // An account has a sign-in of its own; the agent's stands for the usual one.
    let own_sign_in = default_one.map(|c| &c["account"]).filter(|a| a.is_object());
    let connection = if default == SIGN_IN || own_sign_in.is_some() {
        let signed_in = &own_sign_in.unwrap_or(&agent)["signedIn"];
        if *signed_in == json!(value("SIGN_IN_STATES", "yes")) {
            value("CONNECTIONS", "subscription")
        } else {
            value("CONNECTIONS", "none")
        }
    } else if is_key {
        if default_has_key {
            value("CONNECTIONS", "apiKey")
        } else {
            value("CONNECTIONS", "none")
        }
    } else {
        value("CONNECTIONS", "custom")
    };
    agent["connection"] = json!(connection);
    mark_entries(host, &mut agent, config.host(host));
    agent["plugin"] = plugin_json(host, None);
    for each in agent["connections"].as_array_mut().into_iter().flatten() {
        if each["account"].is_object() {
            let id = each["id"].as_str().unwrap_or_default();
            let folder = accounts::in_config(host, id, &config);
            each["account"]["plugin"] = plugin_json(host, folder.as_deref());
        }
    }
    agent["triable"] = json!(hosts::field(host, "ASK_ARGS").is_some_and(|a| !a.is_empty()));
    agent["lastTry"] = last_try(host, &default);
    agent["takesApiKey"] = json!(key_variable(host).is_some());
    agent["signInCommand"] = json!(hosts::sign_in_command(host));
    mark_sign_ins(host, &mut agent);
    agent["guideUrl"] = json!(hosts::field(host, "GUIDE_URL").unwrap_or_default());
    Ok(agent)
}

/// How long an agent has for one tiny request; some start slowly.
const TRY_LIMIT: Duration = Duration::from_secs(90);

/// What came back the last time each connection was tried, by its account, until the app closes: a
/// sign-in read as good can have expired, and one nothing reads can be fine.
static TRIED: LazyLock<Mutex<HashMap<(String, String), Value>>> = LazyLock::new(Mutex::default);

fn last_try(host: &str, connection: &str) -> Value {
    TRIED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get(&(host.to_owned(), connection.to_owned()))
        .cloned()
        .unwrap_or(Value::Null)
}

/// Drop what `connection` answered when it was tried: it says nothing of the sign-in or key it has now.
fn forget_try(host: &str, connection: &str) {
    TRIED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .remove(&(host.to_owned(), connection.to_owned()));
}

/// One request to an agent's CLI, which answers it and exits.
#[derive(Debug, Clone, Copy)]
pub struct OneRequest<'a> {
    pub host: &'a str,
    /// Its options, the model's among them.
    pub flags: &'a [String],
    pub env: &'a [(String, String)],
    pub words: &'a str,
    pub dir: &'a Path,
    /// Whether the agent is told to trust the folder it runs in.
    pub trusts: bool,
}

/// The CLI of `host`, and what it takes to answer one request.
fn answers_one(host: &str) -> Result<(String, String), String> {
    let args = hosts::field(host, "ASK_ARGS").unwrap_or_default();
    let cli = crate::host::cli::of(host);
    if args.is_empty() || cli.is_empty() {
        return Err(format!(
            "{} answers no single request",
            host_registry::title(host)
        ));
    }
    Ok((cli, args))
}

/// The command that puts `asked` to its agent, started as no part of the conversation or the shift
/// that asks.
///
/// # Errors
/// An agent whose CLI answers no single request.
pub fn one_request(asked: &OneRequest<'_>) -> Result<crate::system::process::Command, String> {
    let (cli, args) = answers_one(asked.host)?;
    let trust = hosts::field(asked.host, "TRUST_FLAG").unwrap_or_default();
    let mut command = crate::system::process::Command::new(crate::system::process::invocable(&cli));
    let mut words = args
        .split_whitespace()
        .filter(|word| asked.trusts || *word != trust)
        .peekable();
    // A subcommand comes first; the options are its own.
    if let Some(subcommand) = words.next_if(|w| !w.starts_with(['-', '@'])) {
        command.arg(subcommand);
    }
    command.args(asked.flags);
    command.args(words.map(|w| w.replace("@PROMPT@", asked.words)));
    command
        .current_dir(asked.dir)
        .envs(asked.env.iter().map(|(k, v)| (k, v)));
    for name in super::connectors::session_marks() {
        command.env_remove(name);
    }
    Ok(command)
}

/// Try `host` with one tiny request, on the connection, model and effort `body` names, and say
/// what came back. It spends a little of the person's usage, so it runs only when they ask.
///
/// # Errors
/// No such agent, one whose CLI answers no single request, or a seat that cannot be launched.
pub fn try_agent(host: &str, body: &Value) -> Result<Value, AgentError> {
    let host = known(host)?;
    let invalid = |why: String| AgentError::Invalid(refusal("fields"), why);
    let named = |key: &str| body[key].as_str().unwrap_or_default().to_owned();
    let (connection, model, effort) = (named("connection"), named("model"), named("effort"));
    let (cli, _) = answers_one(host).map_err(invalid)?;
    let choice = launch_choice(&hosts::spelling(host), &model, &effort, &[]).map_err(invalid)?;
    let env = environment_for(host, Some(connection.as_str()).filter(|c| !c.is_empty()))
        .map_err(invalid)?;
    // A folder of its own: it reads nothing of the person's and belongs to no shift.
    let folder = crate::system::env::temp_dir().join(format!(
        "nightshift-try-{}",
        crate::crew::worker::new_uuid()
    ));
    crate::system::fs::create_dir_all(&folder)
        .map_err(|e| invalid(format!("no folder to try it in, {}: {e}", folder.display())))?;
    let command = one_request(&OneRequest {
        host,
        flags: &choice.flags,
        env: &env,
        words: trial::REQUEST,
        dir: &folder,
        trusts: true,
    })
    .map_err(invalid)?;
    let (printed, exit) = {
        let slot = slot(host);
        let _alone = slot.lock().unwrap_or_else(PoisonError::into_inner);
        hosts::captured(command, &cli, true, TRY_LIMIT)
    };
    if let Err(e) = crate::system::fs::remove_dir_all(&folder) {
        eprintln!("ns ui: {} was not removed: {e}", folder.display());
    }
    let answer = trial::read(&printed, exit);
    if answer != trial::Answer::Ready {
        eprintln!(
            "ns ui: trying {host} gave {} (exit {exit:?}): {}",
            answer.key(),
            trial::said(&printed, answer).unwrap_or_default()
        );
    }
    let tried = json!({
        "answer": value("TRY_ANSWERS", answer.key()),
        "said": trial::said(&printed, answer),
        "model": (!model.is_empty()).then_some(model),
        "at": crate::system::clock::utc_millis(),
    });
    let on = if connection.is_empty() {
        default_connection(host)
    } else {
        connection
    };
    TRIED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert((host.to_owned(), on), tried);
    forget_answers();
    agent(host)
}

/// When the kept list for the connection `body` names, or the default connection, does not name
/// the model `body` names, ask that agent's CLI once more and answer with the agent as it then
/// stands. A model the kept list already names is not asked for again.
///
/// # Errors
/// No such agent or connection, or a model id that is not one.
pub fn confirm_model(host: &str, body: &Value) -> Result<Value, AgentError> {
    let host = known(host)?;
    let model = body["model"].as_str().unwrap_or_default();
    if !nightshift_domain::worker_choice::name_ok(model) {
        return Err(AgentError::Invalid(
            refusal("modelId"),
            format!("{model} is not a model id: one word, no spaces"),
        ));
    }
    let config = config()?;
    let named = body["connection"].as_str().filter(|id| !id.is_empty());
    let connection = named.map_or_else(|| default_connection(host), str::to_owned);
    connection_named(host, &connection, &config)?;
    {
        let slot = slot(host);
        let _alone = slot.lock().unwrap_or_else(PoisonError::into_inner);
        host_registry::confirm_model(host, &connection, model);
    }
    agent(host)
}

/// The id of the account of `host` that `body` names, and what an environment gains to run on it;
/// the host's own sign-in and nothing when it names none.
fn account_in(host: &str, body: &Value) -> Result<(String, Vec<(String, String)>), AgentError> {
    let named = body["connection"].as_str().filter(|id| !id.is_empty());
    let Some(id) = named.filter(|id| *id != SIGN_IN) else {
        return Ok((SIGN_IN.to_owned(), Vec::new()));
    };
    let config = config()?;
    if !connection_named(host, id, &config)?.is_account() {
        return Err(AgentError::Invalid(
            refusal("unknownConnection"),
            format!(
                "the {id} connection of {} has no sign-in of its own",
                host_registry::title(host)
            ),
        ));
    }
    accounts::make(host, id)
        .map_err(|e| AgentError::Failed(format!("no settings folder for the account {id}: {e}")))?;
    Ok((id.to_owned(), accounts::environment(host, id, &config)))
}

/// Start the sign-in of `host`, or of the account of it that `body` names as `connection`, which
/// opens the browser, and answer with the agent as it stands: its next readings say when the
/// sign-in has ended. Runs only on the person's own click.
///
/// # Errors
/// No such agent or account, a CLI with no sign-in command, or one that could not start.
pub fn sign_in(host: &str, body: &Value) -> Result<Value, AgentError> {
    let host = known(host)?;
    let (id, env) = account_in(host, body)?;
    super::agent_sign_in::start(host, &id, &env, |host, id| {
        // What it answered before it was signed in says nothing now.
        forget_try(host, id);
        forget_answers();
    })
    .map_err(|why| {
        AgentError::Invalid(
            refusal("fields"),
            format!("{}: {why}", host_registry::title(host)),
        )
    })?;
    agent(host)
}

/// Install the plugin into `host`, or into the account of it that `body` names as `connection`,
/// with its own commands, or update the copy it has.
///
/// # Errors
/// No such agent or account, one the app cannot install into, or a command that fails.
pub fn install_plugin(host: &str, body: &Value) -> Result<Value, AgentError> {
    let host = known(host)?;
    let (id, env) = account_in(host, body)?;
    let account = accounts::of(host, &id);
    let account = account.as_deref();
    let installed = crate::installed::installs::current_in(host, account).is_some();
    let commands = plugin_commands(host, installed);
    let cli = crate::host::cli::of(host);
    if commands.is_empty() || cli.is_empty() {
        return Err(AgentError::Invalid(
            refusal("pluginInstall"),
            format!(
                "the app cannot install the plugin into {}; follow its guide",
                host_registry::title(host)
            ),
        ));
    }
    for args in commands {
        let mut cmd = crate::system::process::Command::new(crate::system::process::invocable(&cli));
        cmd.args(&args).envs(env.iter().map(|(k, v)| (k, v)));
        let done = crate::system::process::run_bounded(cmd, COMMAND_TIMEOUT, OUTPUT_LIMIT)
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
    fetch_core(host, account)?;
    agent(host)
}

/// Whether the app can update `host`'s copy with the host's own command.
#[must_use]
pub fn updates_plugin(host: &str) -> bool {
    !plugin_commands(host, true).is_empty()
}

/// Install, into the copy just installed into `host`, the core this app runs, so its hooks run from
/// the next session on: from this core's own file, checked against the digest that copy pins, with
/// nothing downloaded. A copy that pins another core says so.
fn fetch_core(host: &str, account: Option<&Path>) -> Result<(), AgentError> {
    let copy = crate::installed::installs::integration_in(host, account);
    let Some(root) = copy.root() else {
        return Ok(());
    };
    if !root.join("runtime/install-core").holds_file()
        || crate::installed::plugin::core_exe(root).is_some()
    {
        return Ok(());
    }
    let own = crate::system::env::current_exe().map_err(|e| {
        AgentError::Failed(format!(
            "the plugin is in {}, and the app cannot name its own core to install there: {e}",
            host_registry::title(host)
        ))
    })?;
    let own = own.display().to_string();
    crate::installed::plugin::run_launcher(root, &["install-core", "--from", &own]).map_err(|e| {
        AgentError::Failed(format!(
            "the plugin is in {}, and its core could not be installed: {e}",
            host_registry::title(host)
        ))
    })
}

/// The connection `id` of `host`, when it takes a key.
fn keyed(host: &str, id: &str) -> Result<Connection, AgentError> {
    keyed_in(host, id, &config()?)
}

/// [`keyed`], as `config` describes the connection.
fn keyed_in(host: &str, id: &str, config: &Config) -> Result<Connection, AgentError> {
    let found = connection_named(host, id, config)?;
    if found.key_variable.is_none() {
        return Err(AgentError::Invalid(
            refusal("noKeyVariable"),
            format!(
            "the {id} connection of {} takes no key: name the variable its key travels in first",
            host_registry::title(host)
        ),
        ));
    }
    Ok(found)
}

/// Keep `key` as the key of `connection` on `host`.
///
/// # Errors
/// No such agent or connection, one that takes no key, no keychain, a key that is not one line
/// of printable text, or a keychain that refuses it.
pub fn save_key(host: &str, connection: &str, key: &str) -> Result<Value, AgentError> {
    let host = known(host)?;
    let found = keyed(host, connection)?;
    keychain::save(
        &agents_config::key_account(host, &found.id),
        savable_key(key)?,
    )
    .map_err(AgentError::Failed)?;
    forget_try(host, &found.id);
    agent(host)
}

/// `key` as the keychain takes it.
fn savable_key(key: &str) -> Result<&str, AgentError> {
    if keychain::available().is_err() {
        return Err(AgentError::Invalid(
            refusal("noKeychain"),
            "the computer the app runs on has no keychain it can use, so it cannot keep an API key"
                .into(),
        ));
    }
    let key = key.trim();
    if !KEY_LENGTH.contains(&key.len()) || !key.bytes().all(|b| (0x21..=0x7e).contains(&b)) {
        return Err(AgentError::Invalid(
            refusal("keyShape"),
            "an API key is one line of 8 to 512 characters with no spaces".into(),
        ));
    }
    Ok(key)
}

/// Remove the saved key of `connection` on `host`.
///
/// # Errors
/// No such agent, or a keychain that refuses.
pub fn remove_key(host: &str, connection: &str) -> Result<Value, AgentError> {
    let host = known(host)?;
    if keychain::available().is_ok() {
        keychain::remove(&agents_config::key_account(host, connection))
            .map_err(AgentError::Failed)?;
    }
    agent(host)
}

fn change(
    host: &str,
    edit: impl FnOnce(&mut Config) -> Result<(), AgentError>,
) -> Result<Value, AgentError> {
    let host = known(host)?;
    {
        let _alone = CONFIG.lock().unwrap_or_else(PoisonError::into_inner);
        let mut config = config()?;
        edit(&mut config)?;
        agents_config::write(&config).map_err(AgentError::Failed)?;
    }
    agent(host)
}

/// Which part of a connection `body` cannot be taken, by the name the contract gives the reason.
fn connection_refusal(body: &Value) -> &'static str {
    let key_variable = body
        .get("keyVariable")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|name| !name.is_empty());
    let settings: Vec<&String> = body
        .get("environment")
        .and_then(Value::as_object)
        .map_or_default(|vars| vars.keys().collect());
    if key_variable.is_some_and(|name| !identity::variable_ok(name)) {
        refusal("keyVariable")
    } else if settings.iter().any(|name| !identity::variable_ok(name)) {
        refusal("settingName")
    } else if settings.iter().any(|name| identity::names_a_secret(name)) {
        refusal("settingCredential")
    } else {
        refusal("fields")
    }
}

/// Write what a person says about `connection` on `host`: a connection of their own, or a label,
/// a provider and settings on one the host has. The models written for it stay. A `key` in `body`
/// goes into the keychain and nowhere else; when it is refused, nothing is written.
///
/// # Errors
/// No such agent, an id or a field that is not one, a setting that carries a credential, or a key
/// that is not one or that the connection does not take.
pub fn put_connection(host: &str, connection: &str, body: &Value) -> Result<Value, AgentError> {
    if !identity::connection_id_ok(connection) {
        return Err(AgentError::Invalid(
            refusal("connectionId"),
            format!("{connection} is not a connection id: lower-case letters, digits, - _ and ."),
        ));
    }
    let host = known(host)?;
    let seen = config()?.host(host).is_some_and(|n| n.sign_in.is_some());
    if !seen {
        // Reading the agent remembers a sign-in that works, so a key added beside it is no default.
        agent(host)?;
    }
    let mut body = body.clone();
    let key = body.as_object_mut().and_then(|fields| fields.remove("key"));
    let body = &body;
    let mut note = ConnectionNote::from_json(body)
        .map_err(|why| AgentError::Invalid(connection_refusal(body), why))?;
    if note.account {
        make_account(host, connection)?;
    }
    if let Some(key) = key.as_ref().and_then(Value::as_str) {
        let key = savable_key(key)?;
        let mut asked = config()?;
        *asked.host_mut(host).connection_mut(connection) = note.clone();
        keyed_in(host, connection, &asked)?;
        keychain::save(&agents_config::key_account(host, connection), key)
            .map_err(AgentError::Failed)?;
        forget_try(host, connection);
    }
    change(host, |config| {
        let kept = config.host_mut(host).connection_mut(connection);
        // What came back was for the settings it had; a new name alone changes nothing of that.
        if (&kept.environment, &kept.key_variable) != (&note.environment, &note.key_variable) {
            forget_try(host, connection);
        }
        if body.get("models").is_none() {
            note.models = std::mem::take(&mut kept.models);
        }
        *kept = note;
        settle_default(host, config);
        Ok(())
    })
}

/// Make the settings folder of the account `id` a person adds to `host`.
fn make_account(host: &'static str, id: &str) -> Result<(), AgentError> {
    if accounts::variable(host).is_none() {
        return Err(AgentError::Invalid(
            refusal("oneAccount"),
            format!(
                "{} keeps one sign-in for the whole computer, so it takes no second account",
                host_registry::title(host)
            ),
        ));
    }
    if [SIGN_IN, API_KEY].contains(&id) {
        return Err(AgentError::Invalid(
            refusal("connectionId"),
            format!("{id} is a connection the agent has itself: give the account another name"),
        ));
    }
    accounts::make(host, id)
        .map_err(|e| AgentError::Failed(format!("no settings folder for the account {id}: {e}")))
}

/// Give a host whose default connection is none of the person's the first of theirs that can run,
/// so an agent that has only a key runs on it. A default they chose and still have stays.
fn settle_default(host: &str, config: &mut Config) {
    let signs_in = config.host(host).and_then(|n| n.sign_in) == Some(SignInEntry::Added);
    if signs_in || default_in(host, config) != SIGN_IN {
        return;
    }
    let is_ready = |c: &Connection| {
        c.key_variable.is_none()
            || matches!(
                keychain::read(&agents_config::key_account(host, &c.id)),
                Ok(Some(_))
            )
    };
    let next = connections(host, config)
        .into_iter()
        .find(|c| c.id != SIGN_IN && is_ready(c));
    if let Some(next) = next {
        config.host_mut(host).default_connection = Some(next.id);
    }
}

/// Take `connection` off the person's connections of `host`. One with a key goes with its key and
/// what was written about it. The host's own sign-in stays signed in on the computer, and what
/// runs on it goes on; it is offered nowhere until the person adds it again. An account's settings
/// folder stays too, signed in: added again under the same name, it goes on from there.
///
/// # Errors
/// No such agent, or a keychain or a file that refuses.
pub fn remove_connection(host: &str, connection: &str) -> Result<Value, AgentError> {
    let host = known(host)?;
    if connection != SIGN_IN && keychain::available().is_ok() {
        keychain::remove(&agents_config::key_account(host, connection))
            .map_err(AgentError::Failed)?;
    }
    change(host, |config| {
        let note = config.host_mut(host);
        if connection == SIGN_IN {
            note.sign_in = Some(SignInEntry::Removed);
        } else {
            note.connections.retain(|(id, _)| id != connection);
        }
        if note.default_connection.as_deref() == Some(connection) {
            note.default_connection = None;
        }
        settle_default(host, config);
        Ok(())
    })
}

/// Add `host`'s own sign-in to the person's connections, signed in or not.
///
/// # Errors
/// No such agent, a connection that is not its sign-in, or a file that refuses.
pub fn add_sign_in(host: &str, connection: &str) -> Result<Value, AgentError> {
    if connection != SIGN_IN {
        return Err(AgentError::Invalid(
            refusal("unknownConnection"),
            format!("only the {SIGN_IN} connection is added without settings, not {connection}"),
        ));
    }
    change(host, |config| {
        config.host_mut(host).sign_in = Some(SignInEntry::Added);
        Ok(())
    })
}

/// Write what a person says about `model` within `connection` on `host`: a model added by hand,
/// or an alias, a window, capabilities and effort levels for one the host lists. A field `body`
/// leaves out stays as it was written, and a null one goes back to what the host says.
///
/// # Errors
/// No such agent or connection, or a field that is not one.
pub fn put_model(
    host: &str,
    connection: &str,
    model: &str,
    body: &Value,
) -> Result<Value, AgentError> {
    if !nightshift_domain::worker_choice::name_ok(model) {
        return Err(AgentError::Invalid(
            refusal("modelId"),
            format!("{model} is not a model id: one word, no spaces"),
        ));
    }
    change(host, |config| {
        connection_named(host, connection, config)?;
        let models = &mut config.host_mut(host).connection_mut(connection).models;
        let at = models.iter().position(|(id, _)| id == model);
        let note = at
            .map_or_else(ModelNote::default, |at| models[at].1.clone())
            .changed(body)
            .map_err(|why| AgentError::Invalid(refusal("fields"), why))?;
        match at {
            Some(at) => models[at].1 = note,
            None => models.push((model.to_owned(), note)),
        }
        Ok(())
    })
}

/// Forget what a person wrote about `model`; a model the host lists stays listed.
///
/// # Errors
/// No such agent, or a file that refuses.
pub fn remove_model(host: &str, connection: &str, model: &str) -> Result<Value, AgentError> {
    change(host, |config| {
        config
            .host_mut(host)
            .connection_mut(connection)
            .models
            .retain(|(id, _)| id != model);
        Ok(())
    })
}

/// Choose the connection a seat on `host` that names none runs on; `None` goes back to the
/// host's own default.
///
/// # Errors
/// No such agent or connection.
pub fn set_default_connection(host: &str, connection: Option<&str>) -> Result<Value, AgentError> {
    change(host, |config| {
        if let Some(id) = connection {
            connection_named(host, id, config)?;
        }
        config.host_mut(host).default_connection = connection.map(str::to_owned);
        Ok(())
    })
}

/// Name the program that is `host`'s CLI by its full path; `None` has it looked up on PATH again.
///
/// # Errors
/// No such agent, a path that is no program of that agent, or a file that refuses.
pub fn set_program(host: &str, path: Option<&str>) -> Result<Value, AgentError> {
    let host = known(host)?;
    let path = path.map(str::trim).filter(|path| !path.is_empty());
    if let Some(why) = path.and_then(|path| crate::host::cli::refused(host, Path::new(path))) {
        return Err(AgentError::Invalid(refusal("program"), why));
    }
    change(host, |config| {
        config.host_mut(host).program = path.map(str::to_owned);
        Ok(())
    })
}

/// Choose what a schedule that names no agent runs on; `None` leaves it to the agents installed.
///
/// # Errors
/// A seat that is not one, an agent that is not registered or a connection it does not have, or a
/// file that refuses.
pub fn set_schedule_default(seat: Option<&str>) -> Result<Value, AgentError> {
    let _alone = CONFIG.lock().unwrap_or_else(PoisonError::into_inner);
    let mut config = config()?;
    let parsed = match seat.map(str::trim).filter(|s| !s.is_empty()) {
        None => None,
        Some(text) => {
            let seat = Seat::parse(text).ok_or_else(|| {
                AgentError::Invalid(refusal("seatText"), format!(
                    "`{text}` is not `host`, `host/connection`, or one of them with `model <id>` and `effort <level>`"
                ))
            })?;
            known(&seat.host)?;
            if let Some(connection) = &seat.connection {
                connection_named(&seat.host, connection, &config)?;
            }
            Some(seat)
        }
    };
    config.schedule_default = parsed;
    agents_config::write(&config).map_err(AgentError::Failed)?;
    Ok(overview())
}

/// What a schedule that names no agent runs on: the seat the person configured, else the first
/// registered host whose CLI is installed and that offers what the schedule needs (`fits`).
///
/// # Errors
/// Nothing is configured and no installed agent fits, and what to do.
pub fn schedule_default(fits: impl Fn(&str) -> bool, need: &str) -> Result<Seat, String> {
    if let Some(seat) = agents_config::read()?.schedule_default {
        return Ok(seat);
    }
    hosts()
        .into_iter()
        .find(|host| {
            fits(host)
                && crate::host::cli::found(host).path.is_some()
        })
        .map(|host| Seat::legacy(host, None, None))
        .ok_or_else(|| {
            format!(
                "the schedule names no agent, no default is configured, and no installed agent can {need}: name an agent on the schedule, or set the schedule default in the app's Settings, under Schedules"
            )
        })
}
