//! What each registered host can do above its hook-time adapter: hold a conversation with the app
//! and keep a watchman over an unattended shift. Shared code asks this registry for a capability
//! and never names a host; a host that did not register a capability does not offer it, and
//! everything else about it still works.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, LazyLock, Mutex, PoisonError, RwLock};

use serde_json::{json, Value};

use crate::crew::agents_config;
use crate::crew::offered_models;
use crate::crew::tool_selection;
use crate::host::accounts;
use crate::host::host_adapter::HostAdapter;
use crate::host::hosts::{self, Listing, Registration};
use crate::system::keychain;
use nightshift_domain::agent_identity::{
    self as identity, Config, Connection, Kind, API_KEY, SIGN_IN,
};
use nightshift_domain::attachment::{ImageBy, Reach, Takes};

use crate::app::connectors::{self, Agent, Hooks, Launch, Spawner};
use crate::watchman::WatchHost;

/// Starts a host's agent for a conversation.
pub type ChatLauncher =
    Arc<dyn Fn(&Spawner, Launch, &Arc<Hooks>) -> Result<Arc<dyn Agent>, String> + Send + Sync>;

/// Makes a host's watchman adapter.
pub(crate) type WatchmanFactory = fn() -> Box<dyn WatchHost>;

/// The capabilities a host registers above its descriptor and hook adapter.
#[derive(Clone, Default)]
pub struct Capabilities {
    chat: Option<ChatLauncher>,
    waits: bool,
    watchman: Option<WatchmanFactory>,
}

impl Capabilities {
    /// A host that holds conversations through `launcher`.
    #[must_use]
    pub fn with_chat(mut self, launcher: ChatLauncher) -> Self {
        self.chat = Some(launcher);
        self
    }

    /// A host whose agent waits for a tool as long as the person takes to answer, so a call they
    /// are asked about comes back with their answer.
    #[must_use]
    pub fn that_waits(mut self) -> Self {
        self.waits = true;
        self
    }

    /// A host whose unattended shifts `factory`'s watchman supervises.
    #[must_use]
    pub(crate) fn with_watchman(mut self, factory: WatchmanFactory) -> Self {
        self.watchman = Some(factory);
        self
    }
}

static REGISTRY: LazyLock<RwLock<BTreeMap<String, Capabilities>>> = LazyLock::new(|| {
    let mut all = BTreeMap::new();
    for (host, capabilities) in connectors::shipped()
        .into_iter()
        .map(|(host, chat, waits)| {
            let holds = Capabilities::default().with_chat(chat);
            (host, if waits { holds.that_waits() } else { holds })
        })
    {
        all.insert(host.to_owned(), capabilities);
    }
    for (host, factory) in crate::watchman::shipped() {
        let entry: &mut Capabilities = all.entry(host.to_owned()).or_default();
        *entry = entry.clone().with_watchman(factory);
    }
    RwLock::new(all)
});

/// Register a host beside the shipped ones: its descriptor and hook adapter, and what it can do
/// above them. Nothing else needs to change for its registered operations to work.
///
/// # Errors
/// The descriptor names no host, or the host is registered already.
pub fn register(registration: Registration, capabilities: Capabilities) -> Result<(), String> {
    let name = registration
        .descriptor
        .lines()
        .find_map(|l| l.strip_prefix("NS_HOST="))
        .unwrap_or_default()
        .trim_matches('\'')
        .to_owned();
    hosts::register(registration)?;
    REGISTRY
        .write()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .insert(name, capabilities);
    Ok(())
}

fn of(host: &str) -> Capabilities {
    REGISTRY
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .get(host)
        .cloned()
        .unwrap_or_default()
}

/// The launcher of `host`'s conversations; `None` when the host holds none with the app.
#[must_use]
pub fn chat(host: &str) -> Option<ChatLauncher> {
    of(host).chat
}

/// Whether `host`'s agent waits for a tool as long as the person takes to answer.
#[must_use]
pub fn waits_for_the_person(host: &str) -> bool {
    of(host).waits
}

/// `host`'s watchman adapter; `None` when nothing supervises an unattended shift on it.
#[must_use]
pub(crate) fn watchman(host: &str) -> Option<Box<dyn WatchHost>> {
    of(host).watchman.map(|factory| factory())
}

/// How a host takes an effort in one kind of launch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EffortSupport {
    /// The launch passes the level on its own.
    Native,
    /// The level is part of the model id, so it needs a model.
    InModel,
    /// The launch has no way to pass a level.
    Unavailable,
}

impl EffortSupport {
    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            Self::Native => "native",
            Self::InModel => "model",
            Self::Unavailable => "none",
        }
    }
}

/// What a host offers, each capability on its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Offers {
    /// A conversation with the app.
    pub chat: bool,
    /// An unattended worker a watchman supervises and revives.
    pub worker: bool,
    /// A scheduled entry the plugin registers with the operating system.
    pub schedule: bool,
    pub chat_effort: EffortSupport,
    pub worker_effort: EffortSupport,
}

/// How `host`'s conversations take an effort, from its descriptor's `CHAT_EFFORT`.
#[must_use]
pub fn chat_effort(host: &str) -> EffortSupport {
    match hosts::field(host, "CHAT_EFFORT").as_deref() {
        Some("native") => EffortSupport::Native,
        Some("model") => EffortSupport::InModel,
        _ => EffortSupport::Unavailable,
    }
}

/// How a host compacts a conversation when asked to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Compact {
    /// A message the host reads as the request, such as a slash command.
    Message(String),
    /// A request of the host's own protocol.
    Request,
}

/// How `host` compacts a conversation on request, from its descriptor's `CHAT_COMPACT`: the
/// word `request`, or the message that asks for it. `None` for a host with no way to.
#[must_use]
pub fn chat_compact(host: &str) -> Option<Compact> {
    match hosts::field(host, "CHAT_COMPACT").as_deref().map(str::trim) {
        None | Some("") => None,
        Some("request") => Some(Compact::Request),
        Some(message) => Some(Compact::Message(message.to_owned())),
    }
}

/// Whether `host` forks one of its conversations through an earlier turn, from its descriptor's
/// `CHAT_FORK`. A host that does not is given the history up to that point instead.
#[must_use]
pub fn chat_forks(host: &str) -> bool {
    hosts::field(host, "CHAT_FORK").as_deref().map(str::trim) == Some("turn")
}

/// What `host`'s conversations take in a message, from its descriptor's `CHAT_IMAGES`,
/// `CHAT_IMAGE_BYTES`, `CHAT_IMAGE_BY` and `CHAT_FILES`. A host that names none of them takes
/// words alone.
///
/// # Errors
/// `CHAT_IMAGE_BYTES` is not a whole number of bytes, or `CHAT_IMAGE_BY` or `CHAT_FILES` is not
/// a way the app knows, with the host and the field named.
pub fn chat_takes(host: &str) -> Result<Takes, String> {
    let read = |name: &str| {
        hosts::field(host, name)
            .unwrap_or_default()
            .trim()
            .to_owned()
    };
    let wrong = |name: &str, v: &str| {
        format!("the {host} descriptor's NS_HOST_{name} is not one the app reads: {v:?}")
    };
    let bytes = read("CHAT_IMAGE_BYTES");
    let image_bytes = if bytes.is_empty() {
        None
    } else {
        Some(
            bytes
                .parse::<u64>()
                .map_err(|_| wrong("CHAT_IMAGE_BYTES", &bytes))?,
        )
    };
    let image_by = match read("CHAT_IMAGE_BY").as_str() {
        "" | "data" => ImageBy::Data,
        "path" => ImageBy::Path,
        other => return Err(wrong("CHAT_IMAGE_BY", other)),
    };
    let reach = match read("CHAT_FILES").as_str() {
        "path" => Reach::Path,
        "" => Reach::Nowhere,
        other => return Err(wrong("CHAT_FILES", other)),
    };
    Ok(Takes {
        image_types: read("CHAT_IMAGES")
            .split_whitespace()
            .map(str::to_owned)
            .collect(),
        image_bytes,
        image_by,
        reach,
    })
}

/// What `host` offers; `None` for a host that is not registered.
#[must_use]
pub fn offers(host: &str) -> Option<Offers> {
    let adapter = hosts::adapter(host)?;
    let set = |name| hosts::field(host, name).is_some_and(|v| !v.is_empty());
    let capabilities = of(host);
    let headless = crate::crew::worker::plannable(adapter);
    Some(Offers {
        chat: capabilities.chat.is_some(),
        worker: capabilities.watchman.is_some() && headless,
        schedule: set("SCHEDULE_AGENT"),
        chat_effort: if capabilities.chat.is_some() {
            chat_effort(host)
        } else {
            EffortSupport::Unavailable
        },
        worker_effort: if !headless {
            EffortSupport::Unavailable
        } else if hosts::spelling(host).effort_in_model() {
            EffortSupport::InModel
        } else {
            EffortSupport::Native
        },
    })
}

/// A host's name as a person reads it.
#[must_use]
pub fn title(host: &str) -> String {
    hosts::field(host, "TITLE")
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| host.to_owned())
}

/// The hosts whose workers keep every tool, by the names a person reads, in name order: their
/// CLIs take no choice of the tools a worker starts with.
#[must_use]
pub fn without_tool_selection() -> Vec<String> {
    hosts::names()
        .into_iter()
        .filter(|host| !tool_selection::selects(host))
        .map(title)
        .collect()
}

/// Why `host` cannot hold a conversation, in words a person reads; `None` when it can.
#[must_use]
pub fn chat_unavailable(host: &str) -> Option<String> {
    if !hosts::known(host) {
        return Some(hosts::no_host(host));
    }
    chat(host).is_none().then(|| {
        format!(
            "{} holds no conversation with the app; pick an agent that does",
            title(host)
        )
    })
}

/// Why `host` cannot work a plan unattended, in words a person reads; `None` when it can.
#[must_use]
pub fn worker_unavailable(host: &str) -> Option<String> {
    let Some(offers) = offers(host) else {
        return Some(hosts::no_host(host));
    };
    (!offers.worker).then(|| {
        format!(
            "{} cannot work a plan unattended: nothing supervises or revives a shift on it. Start the plan on an agent that can, or work it in {}'s own window",
            title(host),
            title(host)
        )
    })
}

/// The model and effort a conversation on `host` starts with, as the host takes them: an effort
/// that rides in the model id is joined into it.
///
/// # Errors
/// The host cannot apply the effort as asked, and what to do instead.
pub fn chat_choice(
    host: &str,
    model: Option<&str>,
    effort: Option<&str>,
) -> Result<(Option<String>, Option<String>), String> {
    let model = model.filter(|m| !m.is_empty());
    let Some(effort) = effort.filter(|e| !e.is_empty()) else {
        return Ok((model.map(str::to_owned), None));
    };
    match chat_effort(host) {
        EffortSupport::Native => Ok((model.map(str::to_owned), Some(effort.to_owned()))),
        EffortSupport::InModel => {
            let choice = nightshift_domain::worker_choice::launch_choice(
                &hosts::spelling(host),
                model.unwrap_or_default(),
                effort,
                &[],
            )?;
            Ok((Some(choice.model), None))
        }
        EffortSupport::Unavailable => Err(format!(
            "{} takes no effort in a conversation: it runs each model at its own level, so leave the effort empty",
            title(host)
        )),
    }
}

/// The connections `host` has before anything is discovered: its sign-in, its API key when it
/// takes one, and the person's own, with what the person wrote laid over.
#[must_use]
pub fn connections(host: &str, config: &Config) -> Vec<Connection> {
    let provider = hosts::field(host, "PROVIDER").filter(|p| !p.is_empty());
    let mut built_in = vec![Connection::sign_in(None)];
    if let Some(variable) = hosts::field(host, "KEY_ENV").filter(|v| !v.is_empty()) {
        built_in.push(Connection::api_key(&variable, provider.as_deref()));
    }
    identity::merged(built_in, config.host(host))
}

/// Whether the keychain holds a key for `connection`; `None` when no keychain answers or the
/// connection takes no key.
fn has_key(host: &str, connection: &Connection, keychain_ok: bool) -> Option<bool> {
    connection.key_variable.as_ref()?;
    if !keychain_ok {
        return None;
    }
    match keychain::read(&agents_config::key_account(host, &connection.id)) {
        Ok(found) => Some(found.is_some()),
        Err(e) => {
            eprintln!("ns ui: {e}");
            None
        }
    }
}

/// How long a model list stands before its CLI is asked again. Asking Claude Code opens a session on
/// the person's sign-in, so a page that opens often must not ask each time.
const LISTED_FOR: std::time::Duration = std::time::Duration::from_mins(30);

/// What a model list was asked with: the CLI, the environment, which holds a connection's key,
/// and the signed-in account, which a sign-in made outside the app can change on its own.
type Asked = (std::path::PathBuf, Vec<(String, String)>, String);
type Listed = HashMap<Asked, (std::time::Instant, Listing)>;
type Confirmed = HashMap<(Asked, String), std::time::Instant>;
static LISTED: LazyLock<Mutex<Listed>> = LazyLock::new(Mutex::default);
static CONFIRMED: LazyLock<Mutex<Confirmed>> = LazyLock::new(Mutex::default);

/// Drops every model list kept, and every confirmation that a missing model was asked for again,
/// after a change to an agent that the next reading must show.
pub fn forget_models() {
    LISTED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clear();
    CONFIRMED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clear();
}

/// The key a list is kept by: the CLI, the environment, and the signed-in account.
fn asked_of(adapter: &dyn HostAdapter, cli: &std::path::Path, env: &[(String, String)]) -> Asked {
    (
        cli.to_path_buf(),
        env.to_vec(),
        adapter.listed_account(env).unwrap_or_default(),
    )
}

/// The list kept for `asked` while it is younger than [`LISTED_FOR`].
fn kept_listing(asked: &Asked) -> Option<Listing> {
    LISTED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get(asked)
        .filter(|(at, _)| crate::system::clock::since(*at) < LISTED_FOR)
        .map(|(_, listing)| listing.clone())
}

/// Keep `listing` for `asked`. A list that came back empty is not kept, so the next reading asks
/// again.
fn keep_listing(asked: Asked, listing: &Listing) {
    if listing.models.is_empty() {
        return;
    }
    LISTED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(asked, (crate::system::clock::instant(), listing.clone()));
}

/// Whether `listing` names `model`, by its id or by the full name behind a short id.
fn names_model(listing: &Listing, model: &str) -> bool {
    listing
        .models
        .iter()
        .any(|listed| listed.id == model || listed.full_name.as_deref() == Some(model))
}

/// The CLI and environment [`report`] lists `connection` of `host` with. `None` when that
/// connection is not asked for a list: the CLI is missing, the connection is unknown, or a
/// connection other than the sign-in has no settings and no key of its own.
fn listing_cli_env(
    host: &str,
    connection: &str,
    config: &Config,
    keys: bool,
) -> Option<(std::path::PathBuf, Vec<(String, String)>)> {
    let keychain_ok = keys && keychain::available().is_ok();
    let found = connections(host, config)
        .into_iter()
        .find(|c| c.id == connection)?;
    let env = environment_of(host, &found, config, keychain_ok);
    if found.id != SIGN_IN && env.is_empty() {
        return None;
    }
    let cli = crate::host::cli::found(host).path?;
    Some((cli, env))
}

/// The models `adapter` lists at `cli` with `env`, from the last half hour's answer when there is
/// one. A list that came back empty is asked again. The signed-in account is part of what a list
/// is kept by, so a sign-in made outside the app asks the CLI again. The CLI is asked once.
fn listed(
    adapter: &dyn HostAdapter,
    cli: &std::path::Path,
    env: &[(String, String)],
) -> Option<Listing> {
    let asked = asked_of(adapter, cli, env);
    if let Some(kept) = kept_listing(&asked) {
        return Some(kept);
    }
    let listing = adapter.list_models(cli, env)?;
    keep_listing(asked, &listing);
    Some(listing)
}

/// When the kept list for `connection` of `host` does not name `model`, by id or by full name,
/// ask the CLI once more past that list, keep the new list, and remember that this list and model
/// were confirmed. While that confirmation is younger than [`LISTED_FOR`], the same list and model
/// are not asked again. A list that came back empty changes nothing. When the kept list already
/// names the model, nothing is asked. The next [`report`] gives the new list and writes
/// `agent-models/<host>.json`.
pub fn confirm_model(host: &str, connection: &str, model: &str) {
    let Some(adapter) = hosts::adapter(host) else {
        return;
    };
    let config = agents_config::read_or_empty();
    let Some((cli, env)) = listing_cli_env(host, connection, &config, true) else {
        return;
    };
    let asked = asked_of(adapter, &cli, &env);
    if kept_listing(&asked).is_some_and(|listing| names_model(&listing, model)) {
        return;
    }
    let confirmed = (asked.clone(), model.to_owned());
    let recent = CONFIRMED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get(&confirmed)
        .is_some_and(|at| crate::system::clock::since(*at) < LISTED_FOR);
    if recent {
        return;
    }
    let Some(listing) = adapter.list_models(&cli, &env) else {
        return;
    };
    if listing.models.is_empty() {
        return;
    }
    keep_listing(asked, &listing);
    CONFIRMED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(confirmed, crate::system::clock::instant());
}

fn offers_json(host: &str) -> Value {
    let set = |name| hosts::field(host, name).is_some_and(|v| !v.is_empty());
    offers(host).map_or(Value::Null, |o| {
        json!({
            "chat": o.chat, "shift": o.worker, "schedule": o.schedule,
            "accounts": accounts::variable(host).is_some(),
            "signInProbe": set("AUTH_ARGS"), "apiKey": set("KEY_ENV"),
            "pluginInstall": set("PLUGIN_INSTALL"),
            "chatEffort": o.chat_effort.key(), "shiftEffort": o.worker_effort.key(),
            "chatCompact": o.chat && chat_compact(host).is_some(),
            "toolSelection": tool_selection::selects(host),
        })
    })
}

/// The environment `connection` of `host` runs with: its own settings, its account's, and with
/// `keychain_ok` its saved key.
fn environment_of(
    host: &str,
    connection: &Connection,
    config: &Config,
    keychain_ok: bool,
) -> Vec<(String, String)> {
    let mut env = connection.environment.clone();
    env.extend(accounts::environment(host, &connection.id, config));
    if let (true, Some(variable)) = (keychain_ok, &connection.key_variable) {
        if let Ok(Some(key)) = keychain::read(&agents_config::key_account(host, &connection.id)) {
            env.push((variable.clone(), key));
        }
    }
    env
}

/// What the probes and the configuration say about one host: its CLI, its connections with their
/// models, and what it offers. `keys` reads the keychain for each connection's key state; the
/// command line leaves it alone. The models the host lists are kept for the commands that are given
/// one. `None` for a host that is not registered.
#[must_use]
pub fn report(host: &str, config: &Config, keys: bool) -> Option<Value> {
    let adapter = hosts::adapter(host)?;
    let keychain_ok = keys && keychain::available().is_ok();
    let mut all = connections(host, config);
    let environment = |c: &Connection| environment_of(host, c, config, keychain_ok);
    let sign_in_env = all
        .iter()
        .find(|c| c.id == SIGN_IN)
        .map_or_default(&environment);
    let facts = hosts::facts(host, &sign_in_env, &listed)?;
    let own_provider = hosts::field(host, "PROVIDER").filter(|p| !p.is_empty());
    let mut key_states = Vec::new();
    for connection in &mut all {
        key_states.push(has_key(host, connection, keychain_ok));
        let listing = match (&facts.path, connection.id == SIGN_IN) {
            (Some(_), true) => facts.listing.clone(),
            // A connection with settings or a key of its own may list other models.
            (Some(_), false) => listing_cli_env(host, &connection.id, config, keys)
                .and_then(|(cli, env)| listed(adapter, &cli, &env)),
            (None, _) => None,
        };
        let listing = listing.unwrap_or_default();
        let provider = listing.provider.or_else(|| {
            (connection.kind != Kind::Custom)
                .then(|| own_provider.clone())
                .flatten()
        });
        connection.discover(listing.models, provider);
    }
    if let Err(why) = offered_models::keep(host, all.iter().flat_map(|c| &c.models)) {
        eprintln!("ns: the models {host} lists are not kept for a command to compare with: {why}");
    }
    let default = config
        .host(host)
        .and_then(|n| n.default_connection.clone())
        .unwrap_or_else(|| {
            let saved = all
                .iter()
                .zip(&key_states)
                .any(|(c, key)| c.id == API_KEY && *key == Some(true));
            if saved { API_KEY } else { SIGN_IN }.to_owned()
        });
    let models: Vec<&str> = all
        .iter()
        .find(|c| c.id == default)
        .map_or_default(|c| c.models.iter().map(|m| m.id.as_str()).collect());
    let connections: Vec<Value> = all
        .iter()
        .zip(&key_states)
        .map(|(c, key)| {
            let mut v = c.to_json();
            v["hasKey"] = json!(key);
            v["account"] = Value::Null;
            if c.is_account() {
                let (signed_in, until) = hosts::sign_in_with(host, &environment(c));
                v["account"] = json!({ "signedIn": signed_in, "signedInUntil": until });
            }
            v
        })
        .collect();
    Some(json!({
        "host": host,
        "title": facts.title,
        "cli": facts.cli,
        "path": facts.path.as_ref().map(|p| p.display().to_string()),
        "instead": facts.instead.as_ref().map(|p| p.display().to_string()),
        "warning": facts.warning.as_ref().map(|why| match facts.path {
            Some(_) => format!("{why}."),
            None => format!("{why}. {}", crate::host::cli::what_to_do(host)),
        }),
        "program": config.host(host).and_then(|note| note.program.clone()),
        "installed": facts.path.is_some(),
        "version": facts.version,
        "signedIn": facts.signed_in,
        "signedInUntil": facts.signed_in_until,
        "listsModels": facts.listing.is_some(),
        "defaultConnection": default,
        "connections": connections,
        "models": models,
        "capabilities": offers_json(host),
    }))
}
