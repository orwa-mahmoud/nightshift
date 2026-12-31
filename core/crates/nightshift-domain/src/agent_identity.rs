//! Who does the work: a host runs the agent, a provider connection is how that host reaches a
//! provider, and a model is chosen within a connection. Effort is its own choice beside them. The
//! plugin and the app name all three with the same ids.
//!
//! A record written before connections were named carries a host and a model only; it reads as
//! that host's default connection.

use std::fmt::Write as _;

use serde_json::{json, Map, Value};

use crate::worker_choice::{carried_effort, name_ok};

/// The connection every host has: its own sign-in.
pub const SIGN_IN: &str = "sign-in";
/// The connection of a host that takes one API key from the keychain.
pub const API_KEY: &str = "api-key";
/// The longest id a connection has.
const ID_MAX: usize = 64;
/// The longest alias, label or provider name.
const TEXT_MAX: usize = 120;

/// Whether `id` names a connection: lower-case letters, digits, `-`, `_` and `.`, starting with a
/// letter or digit.
#[must_use]
pub fn connection_id_ok(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= ID_MAX
        && id.starts_with(|c: char| c.is_ascii_lowercase() || c.is_ascii_digit())
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "-_.".contains(c))
}

/// Whether `name` is an environment variable's name.
#[must_use]
pub fn variable_ok(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= TEXT_MAX
        && name.starts_with(|c: char| c.is_ascii_uppercase() || c == '_')
        && name
            .chars()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
}

/// Whether a variable's name says it carries a credential, which belongs in the keychain.
#[must_use]
pub fn names_a_secret(name: &str) -> bool {
    ["KEY", "TOKEN", "SECRET", "PASSWORD", "CREDENTIAL"]
        .iter()
        .any(|word| name.contains(word))
}

/// The parts that together say who works: an agent, its connection, its model and its effort.
pub const SEAT_PARTS: [&str; 4] = ["host", "connection", "model", "effort"];

/// A host, and what was chosen on it. A missing connection is the host's default one.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Seat {
    pub host: String,
    pub connection: Option<String>,
    pub model: Option<String>,
    pub effort: Option<String>,
}

impl Seat {
    /// A seat from a record that names a host and a model only.
    #[must_use]
    pub fn legacy(host: &str, model: Option<&str>, effort: Option<&str>) -> Self {
        let kept = |v: Option<&str>| v.filter(|v| !v.is_empty()).map(str::to_owned);
        Self {
            host: host.to_owned(),
            connection: None,
            model: kept(model),
            effort: kept(effort),
        }
    }

    /// A seat from its parts by the names [`SEAT_PARTS`] gives them; one that says nothing is empty,
    /// and so is the host of a default for whichever host runs.
    #[must_use]
    pub fn of_parts(part: impl Fn(&str) -> String) -> Self {
        let [host, connection, model, effort] = SEAT_PARTS.map(part);
        let said = |v: String| Some(v).filter(|v| !v.is_empty());
        Self {
            host,
            connection: said(connection),
            model: said(model),
            effort: said(effort),
        }
    }

    /// A seat from its text: `host` or `host/connection`, then `model <id>` and `effort <level>`
    /// in either order. `None` when the text names no host or a word is out of place.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let mut words = text.split_whitespace();
        let mut seat = Self::on(words.next()?)?;
        while let Some(key) = words.next() {
            let value = words.next().filter(|v| name_ok(v))?.to_owned();
            match key {
                "model" if seat.model.is_none() => seat.model = Some(value),
                "effort" if seat.effort.is_none() => seat.effort = Some(value),
                _ => return None,
            }
        }
        Some(seat)
    }

    /// The seat on the agent `word` names alone, `host` or `host/connection`. `None` when it names no
    /// host, or no connection after the `/`.
    #[must_use]
    pub fn on(word: &str) -> Option<Self> {
        let (host, connection) = word
            .split_once('/')
            .map_or((word, None), |(h, c)| (h, Some(c)));
        if host.is_empty() || connection.is_some_and(|c| !connection_id_ok(c)) {
            return None;
        }
        Some(Self {
            host: host.to_owned(),
            connection: connection.map(str::to_owned),
            ..Self::default()
        })
    }

    /// The host and the connection as one word, as [`Self::on`] reads it.
    #[must_use]
    pub fn place(&self) -> String {
        match &self.connection {
            Some(c) => format!("{}/{c}", self.host),
            None => self.host.clone(),
        }
    }

    /// Whether both are on the same host and the same connection of it.
    #[must_use]
    pub fn same_place(&self, other: &Self) -> bool {
        self.host == other.host && self.connection == other.connection
    }

    /// The seat as text; a seat on the default connection reads as records always wrote it.
    #[must_use]
    pub fn text(&self) -> String {
        let mut out = self.place();
        for (key, value) in [("model", &self.model), ("effort", &self.effort)] {
            if let Some(v) = value {
                put!(out, " {key} {v}");
            }
        }
        out
    }

    /// The seat as the app contract shapes it.
    #[must_use]
    pub fn to_json(&self) -> Value {
        json!({ "host": self.host, "connection": self.connection, "model": self.model, "effort": self.effort })
    }

    /// A seat as the app contract shapes it: a host that is a line of text, and a connection,
    /// model and effort each text or null. `None` when it is not one.
    #[must_use]
    pub fn from_json(v: &Value) -> Option<Self> {
        let part = |k: &str| match v.get(k) {
            None | Some(Value::Null) => Some(None),
            Some(Value::String(s)) => Some(Some(s.clone())),
            Some(_) => None,
        };
        let host = v.get("host")?.as_str()?;
        if host.trim().is_empty() {
            return None;
        }
        Some(Self {
            host: host.to_owned(),
            connection: part("connection")?,
            model: part("model")?,
            effort: part("effort")?,
        })
    }
}

/// How a connection reaches its provider.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// The host's own sign-in.
    SignIn,
    /// One API key the host reads from a variable.
    ApiKey,
    /// A connection a person described.
    Custom,
}

impl Kind {
    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            Self::SignIn => SIGN_IN,
            Self::ApiKey => API_KEY,
            Self::Custom => "custom",
        }
    }
}

/// Where a fact about a model or a connection came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    /// The host reported it.
    Discovered,
    /// A person wrote it.
    Configured,
}

impl Origin {
    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            Self::Discovered => "discovered",
            Self::Configured => "configured",
        }
    }
}

/// One model within a connection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Model {
    pub id: String,
    /// The full name the host gave for a short id, such as the versioned model behind `opus`;
    /// `None` when the id is all the host said.
    pub full_name: Option<String>,
    /// The name a person gave it.
    pub alias: Option<String>,
    /// What the host calls it.
    pub label: Option<String>,
    /// Tokens the model's window holds; `None` when nobody said.
    pub context_window: Option<u64>,
    pub capabilities: Vec<String>,
    /// The effort levels the model takes; empty when unknown.
    pub efforts: Vec<String>,
    /// The one the host starts on when none is named.
    pub default: bool,
    pub origin: Origin,
}

impl Model {
    /// A model the host listed by id alone.
    #[must_use]
    pub fn discovered(id: &str) -> Self {
        Self {
            id: id.to_owned(),
            full_name: None,
            alias: None,
            label: None,
            context_window: None,
            capabilities: Vec::new(),
            efforts: Vec::new(),
            default: false,
            origin: Origin::Discovered,
        }
    }

    /// The model as the app reads it, with the effort its id already names, such as `high` in
    /// `gpt-5.3-codex-high`, for an agent whose ids carry the effort.
    #[must_use]
    pub fn to_json(&self) -> Value {
        let carried = carried_effort(&self.id);
        json!({
            "id": self.id, "fullName": self.full_name, "alias": self.alias, "label": self.label,
            "contextWindow": self.context_window, "capabilities": self.capabilities,
            "efforts": self.efforts, "default": self.default, "origin": self.origin.key(),
            "carriedEffort": (!carried.is_empty()).then_some(carried),
        })
    }
}

/// One way a host reaches a provider.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Connection {
    pub id: String,
    pub kind: Kind,
    /// Who answers; `None` when nothing says.
    pub provider: Option<String>,
    pub label: Option<String>,
    /// The variable the host reads this connection's credential from.
    pub key_variable: Option<String>,
    /// Settings that are not credentials, by variable name.
    pub environment: Vec<(String, String)>,
    pub models: Vec<Model>,
    pub origin: Origin,
}

impl Connection {
    /// The sign-in connection of a host.
    #[must_use]
    pub fn sign_in(provider: Option<&str>) -> Self {
        Self {
            id: SIGN_IN.to_owned(),
            kind: Kind::SignIn,
            provider: provider.filter(|p| !p.is_empty()).map(str::to_owned),
            label: None,
            key_variable: None,
            environment: Vec::new(),
            models: Vec::new(),
            origin: Origin::Discovered,
        }
    }

    /// The connection of a host that reads one API key from `variable`.
    #[must_use]
    pub fn api_key(variable: &str, provider: Option<&str>) -> Self {
        Self {
            id: API_KEY.to_owned(),
            kind: Kind::ApiKey,
            key_variable: Some(variable.to_owned()),
            ..Self::sign_in(provider)
        }
    }
}

/// What a person wrote about one model.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ModelNote {
    pub alias: Option<String>,
    pub context_window: Option<u64>,
    pub capabilities: Option<Vec<String>>,
    pub efforts: Option<Vec<String>>,
}

/// What a person wrote about one connection: a connection of their own, or notes on a built-in one.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ConnectionNote {
    pub provider: Option<String>,
    pub label: Option<String>,
    pub key_variable: Option<String>,
    pub environment: Vec<(String, String)>,
    /// Whether it is another account of the host, signed in through the host's own sign-in in a
    /// settings folder of its own.
    pub account: bool,
    /// By model id, in the order written.
    pub models: Vec<(String, ModelNote)>,
}

/// Where a host's own sign-in stands among the person's connections. A host nobody has seen signed
/// in has none.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignInEntry {
    /// It is one of them, also while the host is signed out.
    Added,
    /// The person took it off; only they add it again.
    Removed,
}

impl SignInEntry {
    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            Self::Added => "added",
            Self::Removed => "removed",
        }
    }

    fn from_json(host: &str, v: Option<&Value>) -> Result<Option<Self>, String> {
        match v {
            None | Some(Value::Null) => Ok(None),
            Some(word) => [Self::Added, Self::Removed]
                .into_iter()
                .find(|e| word == e.key())
                .map(Some)
                .ok_or_else(|| format!("the sign-in of {host} is `added` or `removed`")),
        }
    }
}

/// What a person wrote about one host.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HostNote {
    pub sign_in: Option<SignInEntry>,
    /// The full path of its CLI, for a person who names it; else it is looked up.
    pub program: Option<String>,
    /// The connection a seat that names none runs on.
    pub default_connection: Option<String>,
    /// By connection id, in the order written.
    pub connections: Vec<(String, ConnectionNote)>,
}

/// Everything a person configured about agents.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Config {
    /// By host name, in the order written.
    pub hosts: Vec<(String, HostNote)>,
    /// What a schedule that names no host runs on.
    pub schedule_default: Option<Seat>,
}

fn short_text(v: Option<&Value>, what: &str) -> Result<Option<String>, String> {
    match v {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => {
            let s = s.trim();
            if s.chars().count() > TEXT_MAX || s.chars().any(char::is_control) {
                return Err(format!(
                    "{what} is one line of at most {TEXT_MAX} characters"
                ));
            }
            Ok((!s.is_empty()).then(|| s.to_owned()))
        }
        Some(_) => Err(format!("{what} is text")),
    }
}

fn words(v: Option<&Value>, what: &str) -> Result<Option<Vec<String>>, String> {
    match v {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Array(items)) => items
            .iter()
            .map(|i| {
                i.as_str()
                    .filter(|w| name_ok(w))
                    .map(str::to_owned)
                    .ok_or_else(|| format!("{what} is a list of single words"))
            })
            .collect::<Result<Vec<_>, _>>()
            .map(Some),
        Some(_) => Err(format!("{what} is a list of single words")),
    }
}

impl ModelNote {
    /// A model's note from its JSON.
    ///
    /// # Errors
    /// A field is not what it should be, in words a person reads.
    pub fn from_json(v: &Value) -> Result<Self, String> {
        let Some(o) = v.as_object() else {
            return Err("a model's settings are an object".into());
        };
        if let Some(k) = o
            .keys()
            .find(|k| !["alias", "contextWindow", "capabilities", "efforts"].contains(&k.as_str()))
        {
            return Err(format!("a model has no setting called {k}"));
        }
        let context_window = match o.get("contextWindow") {
            None | Some(Value::Null) => None,
            Some(n) => Some(n.as_u64().filter(|n| *n > 0).ok_or_else(|| {
                "a model's context window is a whole number of tokens above zero".to_owned()
            })?),
        };
        Ok(Self {
            alias: short_text(o.get("alias"), "a model's alias")?,
            context_window,
            capabilities: words(o.get("capabilities"), "a model's capabilities")?,
            efforts: words(o.get("efforts"), "a model's effort levels")?,
        })
    }

    /// This note once a person changed it: a field `change` leaves out stays as it is, and a null
    /// one is forgotten, so what the host says stands again.
    ///
    /// # Errors
    /// A field is not what it should be, in words a person reads.
    pub fn changed(self, change: &Value) -> Result<Self, String> {
        let told = Self::from_json(change)?;
        let names = |field: &str| change.get(field).is_some();
        Ok(Self {
            alias: if names("alias") {
                told.alias
            } else {
                self.alias
            },
            context_window: if names("contextWindow") {
                told.context_window
            } else {
                self.context_window
            },
            capabilities: if names("capabilities") {
                told.capabilities
            } else {
                self.capabilities
            },
            efforts: if names("efforts") {
                told.efforts
            } else {
                self.efforts
            },
        })
    }

    #[must_use]
    pub fn to_json(&self) -> Value {
        let mut o = Map::new();
        if let Some(a) = &self.alias {
            o.insert("alias".into(), json!(a));
        }
        if let Some(w) = self.context_window {
            o.insert("contextWindow".into(), json!(w));
        }
        if let Some(c) = &self.capabilities {
            o.insert("capabilities".into(), json!(c));
        }
        if let Some(e) = &self.efforts {
            o.insert("efforts".into(), json!(e));
        }
        Value::Object(o)
    }
}

impl ConnectionNote {
    /// A connection's note from its JSON.
    ///
    /// # Errors
    /// A field is not what it should be, or a setting carries a credential.
    pub fn from_json(v: &Value) -> Result<Self, String> {
        let Some(o) = v.as_object() else {
            return Err("a connection's settings are an object".into());
        };
        if let Some(k) = o.keys().find(|k| {
            ![
                "provider",
                "label",
                "keyVariable",
                "environment",
                "account",
                "models",
            ]
            .contains(&k.as_str())
        }) {
            return Err(format!("a connection has no setting called {k}"));
        }
        let account = match o.get("account") {
            None | Some(Value::Null) => false,
            Some(v) => v
                .as_bool()
                .ok_or("whether a connection is an account is true or false")?,
        };
        let key_variable = short_text(o.get("keyVariable"), "a connection's key variable")?;
        if let Some(name) = key_variable.as_deref().filter(|n| !variable_ok(n)) {
            return Err(not_a_variable(name));
        }
        let environment = environment_of(o.get("environment"))?;
        if account && (key_variable.is_some() || !environment.is_empty()) {
            return Err("an account signs in by itself: it has no key and no variables".into());
        }
        let models = model_notes(o.get("models"))?;
        Ok(Self {
            provider: short_text(o.get("provider"), "a connection's provider")?,
            label: short_text(o.get("label"), "a connection's label")?,
            key_variable,
            environment,
            account,
            models,
        })
    }

    #[must_use]
    pub fn to_json(&self) -> Value {
        let mut o = Map::new();
        for (key, value) in [
            ("provider", &self.provider),
            ("label", &self.label),
            ("keyVariable", &self.key_variable),
        ] {
            if let Some(v) = value {
                o.insert(key.into(), json!(v));
            }
        }
        if !self.environment.is_empty() {
            let vars: Map<String, Value> = self
                .environment
                .iter()
                .map(|(k, v)| (k.clone(), json!(v)))
                .collect();
            o.insert("environment".into(), Value::Object(vars));
        }
        if self.account {
            o.insert("account".into(), json!(true));
        }
        if !self.models.is_empty() {
            let models: Map<String, Value> = self
                .models
                .iter()
                .map(|(id, note)| (id.clone(), note.to_json()))
                .collect();
            o.insert("models".into(), Value::Object(models));
        }
        Value::Object(o)
    }
}

/// Why `name` is no environment variable name.
fn not_a_variable(name: &str) -> String {
    format!("{name} is not a variable name: use capital letters, digits and _")
}

/// A connection's environment variables, each a variable name that names no credential, with one
/// line of text.
fn environment_of(v: Option<&Value>) -> Result<Vec<(String, String)>, String> {
    let vars = match v {
        None | Some(Value::Null) => return Ok(Vec::new()),
        Some(Value::Object(vars)) => vars,
        Some(_) => return Err("a connection's environment is an object of variables".into()),
    };
    let mut environment = Vec::new();
    for (name, value) in vars {
        if !variable_ok(name) {
            return Err(not_a_variable(name));
        }
        if names_a_secret(name) {
            return Err(format!(
                "{name} looks like a credential: name it as the connection's key variable and save its value as the connection's key, which is kept in the keychain"
            ));
        }
        let value = value
            .as_str()
            .filter(|t| t.len() <= 2048 && !t.chars().any(char::is_control))
            .ok_or_else(|| format!("the value of {name} is one line of text"))?;
        environment.push((name.clone(), value.to_owned()));
    }
    Ok(environment)
}

/// A connection's notes by model id.
fn model_notes(v: Option<&Value>) -> Result<Vec<(String, ModelNote)>, String> {
    let by_id = match v {
        None | Some(Value::Null) => return Ok(Vec::new()),
        Some(Value::Object(by_id)) => by_id,
        Some(_) => return Err("a connection's models are an object by model id".into()),
    };
    let mut models = Vec::new();
    for (id, note) in by_id {
        if !name_ok(id) {
            return Err(format!("{id} is not a model id: one word, no spaces"));
        }
        models.push((id.clone(), ModelNote::from_json(note)?));
    }
    Ok(models)
}

impl HostNote {
    /// One host's settings: its default connection and its connections by id.
    fn from_json(host: &str, note: &Value) -> Result<Self, String> {
        let Some(o) = note.as_object() else {
            return Err(format!("the settings of {host} are an object"));
        };
        let default_connection =
            short_text(o.get("defaultConnection"), "a host's default connection")?;
        if let Some(c) = default_connection
            .as_deref()
            .filter(|c| !connection_id_ok(c))
        {
            return Err(format!("{c} is not a connection id"));
        }
        let mut connections = Vec::new();
        if let Some(by_id) = o.get("connections").filter(|c| !c.is_null()) {
            let Some(by_id) = by_id.as_object() else {
                return Err(format!("the connections of {host} are an object by id"));
            };
            for (id, c) in by_id {
                if !connection_id_ok(id) {
                    return Err(format!(
                        "{id} is not a connection id: lower-case letters, digits, - _ and ."
                    ));
                }
                connections.push((id.clone(), ConnectionNote::from_json(c)?));
            }
        }
        Ok(Self {
            sign_in: SignInEntry::from_json(host, o.get("signIn"))?,
            program: short_text(o.get("program"), "the path of a host's CLI")?,
            default_connection,
            connections,
        })
    }
}

impl Config {
    /// The configuration from its JSON document; an absent document is an empty configuration.
    ///
    /// # Errors
    /// The document is not what it should be, in words a person reads.
    pub fn from_json(v: Option<&Value>) -> Result<Self, String> {
        let Some(v) = v else {
            return Ok(Self::default());
        };
        let Some(doc) = v.as_object() else {
            return Err("the agents configuration is an object".into());
        };
        let mut config = Self::default();
        if let Some(hosts) = doc.get("hosts").filter(|h| !h.is_null()) {
            let Some(hosts) = hosts.as_object() else {
                return Err("hosts is an object by host name".into());
            };
            for (host, note) in hosts {
                config
                    .hosts
                    .push((host.clone(), HostNote::from_json(host, note)?));
            }
        }
        if let Some(seat) = doc
            .get("defaults")
            .and_then(|d| d.get("schedule"))
            .filter(|s| !s.is_null())
        {
            let text = seat
                .as_str()
                .ok_or("the schedule default is text such as `claude` or `cursor model auto`")?;
            config.schedule_default = Some(Seat::parse(text).ok_or_else(|| {
                format!("the schedule default `{text}` is not `host`, `host/connection`, or one of them with `model <id>` and `effort <level>`")
            })?);
        }
        Ok(config)
    }

    #[must_use]
    pub fn to_json(&self) -> Value {
        let hosts: Map<String, Value> = self
            .hosts
            .iter()
            .map(|(host, note)| {
                let mut o = Map::new();
                if let Some(entry) = note.sign_in {
                    o.insert("signIn".into(), json!(entry.key()));
                }
                if let Some(path) = &note.program {
                    o.insert("program".into(), json!(path));
                }
                if let Some(c) = &note.default_connection {
                    o.insert("defaultConnection".into(), json!(c));
                }
                let connections: Map<String, Value> = note
                    .connections
                    .iter()
                    .map(|(id, c)| (id.clone(), c.to_json()))
                    .collect();
                o.insert("connections".into(), Value::Object(connections));
                (host.clone(), Value::Object(o))
            })
            .collect();
        let mut doc = Map::new();
        doc.insert("version".into(), json!(1));
        doc.insert("hosts".into(), Value::Object(hosts));
        if let Some(seat) = &self.schedule_default {
            doc.insert("defaults".into(), json!({ "schedule": seat.text() }));
        }
        Value::Object(doc)
    }

    /// What was written about `host`.
    #[must_use]
    pub fn host(&self, host: &str) -> Option<&HostNote> {
        self.hosts.iter().find(|(h, _)| h == host).map(|(_, n)| n)
    }

    /// What was written about `host`, made when nothing was.
    pub fn host_mut(&mut self, host: &str) -> &mut HostNote {
        if let Some(at) = self.hosts.iter().position(|(h, _)| h == host) {
            return &mut self.hosts[at].1;
        }
        self.hosts.push((host.to_owned(), HostNote::default()));
        let last = self.hosts.len() - 1;
        &mut self.hosts[last].1
    }
}

impl HostNote {
    /// What was written about the connection `id`.
    #[must_use]
    pub fn connection(&self, id: &str) -> Option<&ConnectionNote> {
        self.connections
            .iter()
            .find(|(c, _)| c == id)
            .map(|(_, n)| n)
    }

    /// How a record names the connection `id`: `None` for a built-in one a seat that names none runs
    /// on too, as records always wrote it.
    #[must_use]
    pub fn told(&self, id: &str) -> Option<String> {
        let built_in = [SIGN_IN, API_KEY].contains(&id);
        let is_usual = self.default_connection.as_deref().is_none_or(|d| d == id);
        (!id.is_empty() && (!built_in || !is_usual)).then(|| id.to_owned())
    }

    /// Whether the connection `id` is an account a person added beside the host's own sign-in.
    #[must_use]
    pub fn is_account(&self, id: &str) -> bool {
        id != SIGN_IN && self.connection(id).is_some_and(|c| c.account)
    }

    /// What was written about the connection `id`, made when nothing was.
    pub fn connection_mut(&mut self, id: &str) -> &mut ConnectionNote {
        if let Some(at) = self.connections.iter().position(|(c, _)| c == id) {
            return &mut self.connections[at].1;
        }
        self.connections
            .push((id.to_owned(), ConnectionNote::default()));
        let last = self.connections.len() - 1;
        &mut self.connections[last].1
    }
}

impl Connection {
    /// A connection of a person's own that says nothing yet.
    fn written_by_person(id: &str) -> Self {
        Self {
            id: id.to_owned(),
            kind: Kind::Custom,
            provider: None,
            label: None,
            key_variable: None,
            environment: Vec::new(),
            models: Vec::new(),
            origin: Origin::Configured,
        }
    }

    /// Whether it is an account a person added beside the host's own sign-in.
    #[must_use]
    pub fn is_account(&self) -> bool {
        self.kind == Kind::SignIn && self.id != SIGN_IN
    }

    /// Lay what a person wrote over it. `host_key` is the variable the host reads its API key from
    /// and the provider it goes to.
    fn lay_over(
        &mut self,
        written: &ConnectionNote,
        host_key: Option<&(Option<String>, Option<String>)>,
    ) {
        if written.provider.is_some() {
            self.provider.clone_from(&written.provider);
        }
        if written.label.is_some() {
            self.label.clone_from(&written.label);
        }
        if written.account && self.kind == Kind::Custom {
            self.kind = Kind::SignIn;
        }
        if self.kind == Kind::Custom {
            self.key_variable.clone_from(&written.key_variable);
            let own_key = host_key.filter(|(variable, _)| {
                self.key_variable == *variable && written.environment.is_empty()
            });
            if let Some((_, provider)) = own_key {
                self.kind = Kind::ApiKey;
                self.provider = self.provider.take().or_else(|| provider.clone());
            }
        }
        self.environment.clone_from(&written.environment);
        self.models
            .extend(written.models.iter().map(|(model, m)| Model {
                alias: m.alias.clone(),
                context_window: m.context_window,
                capabilities: m.capabilities.clone().unwrap_or_default(),
                efforts: m.efforts.clone().unwrap_or_default(),
                origin: Origin::Configured,
                ..Model::discovered(model)
            }));
    }
}

/// A host's connections as a person uses them: the ones the host has, with what was written about
/// them laid over, then the person's own, each with the models written for it. One of their own that
/// is only a key in the variable the host reads its API key from is another API key of the host.
#[must_use]
pub fn merged(built_in: Vec<Connection>, note: Option<&HostNote>) -> Vec<Connection> {
    let mut out = built_in;
    let Some(note) = note else {
        return out;
    };
    let host_key = out
        .iter()
        .find(|c| c.kind == Kind::ApiKey)
        .map(|c| (c.key_variable.clone(), c.provider.clone()));
    for (id, written) in &note.connections {
        let at = out.iter().position(|c| &c.id == id).unwrap_or_else(|| {
            out.push(Connection::written_by_person(id));
            out.len() - 1
        });
        out[at].lay_over(written, host_key.as_ref());
    }
    out
}

impl Model {
    /// What a person wrote about this model, over what the host said about it.
    fn take_written(&mut self, note: Model) {
        if note.alias.is_some() {
            self.alias = note.alias;
        }
        if note.context_window.is_some() {
            self.context_window = note.context_window;
        }
        if !note.capabilities.is_empty() {
            self.capabilities = note.capabilities;
        }
        if !note.efforts.is_empty() {
            self.efforts = note.efforts;
        }
    }
}

impl Connection {
    /// Add what the host listed for this connection. The host's order comes first. What a person
    /// wrote about a listed model wins over what the host said about it, and a model the host
    /// did not list stays, after the listed ones: discovery fills in, and never takes away.
    pub fn discover(&mut self, listed: Vec<Model>, provider: Option<String>) {
        let mut written = std::mem::take(&mut self.models);
        for mut model in listed {
            if let Some(at) = written.iter().position(|w| w.id == model.id) {
                model.take_written(written.remove(at));
            }
            self.models.push(model);
        }
        self.models.append(&mut written);
        if self.provider.is_none() {
            self.provider = provider;
        }
    }

    #[must_use]
    pub fn to_json(&self) -> Value {
        let environment: Map<String, Value> = self
            .environment
            .iter()
            .map(|(k, v)| (k.clone(), json!(v)))
            .collect();
        json!({
            "id": self.id, "kind": self.kind.key(), "provider": self.provider, "label": self.label,
            "keyVariable": self.key_variable, "environment": environment,
            "models": self.models.iter().map(Model::to_json).collect::<Vec<_>>(),
            "origin": self.origin.key(),
        })
    }
}

/// The connection a seat that names none runs on: the one the person chose, else `fallback`.
#[must_use]
pub fn default_connection<'a>(note: Option<&'a HostNote>, fallback: &'a str) -> &'a str {
    note.and_then(|n| n.default_connection.as_deref())
        .unwrap_or(fallback)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_seat_reads_and_writes_the_same_text_and_an_old_record_stays_on_the_default_connection() {
        let seat = Seat::parse("claude/work model opus effort high").expect("a seat");
        assert_eq!(
            (
                seat.host.as_str(),
                seat.connection.as_deref(),
                seat.model.as_deref(),
                seat.effort.as_deref()
            ),
            ("claude", Some("work"), Some("opus"), Some("high"))
        );
        assert_eq!(seat.text(), "claude/work model opus effort high");
        // A picker value from before connections were named.
        let old = Seat::parse("cursor model auto").expect("a seat");
        assert_eq!(
            (old.connection.clone(), old.text().as_str()),
            (None, "cursor model auto")
        );
        assert_eq!(
            Seat::legacy("codex", Some(""), Some("low")).text(),
            "codex effort low"
        );
        assert_eq!(
            Seat::parse("claude effort high").and_then(|s| s.model),
            None
        );
        for bad in [
            "",
            "claude model",
            "claude/Bad Id",
            "claude model a model b",
            "claude speed fast",
        ] {
            assert_eq!(Seat::parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn two_connections_keep_their_own_models_under_one_name() {
        let config = Config::from_json(Some(&json!({ "hosts": { "claude": { "connections": {
            "sign-in": { "models": { "opus": { "alias": "Big", "contextWindow": 1_000_000 }, "mine": {} } },
            "work": { "provider": "Bedrock", "keyVariable": "AWS_BEARER_TOKEN_BEDROCK",
                      "environment": { "CLAUDE_CODE_USE_BEDROCK": "1" },
                      "models": { "opus": { "contextWindow": 200_000, "efforts": ["low"] } } }
        } } } })))
        .expect("reads");
        let mut all = merged(
            vec![
                Connection::sign_in(None),
                Connection::api_key("ANTHROPIC_API_KEY", Some("Anthropic")),
            ],
            config.host("claude"),
        );
        let ids: Vec<&str> = all.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids, ["sign-in", "api-key", "work"]);
        let listed = vec![
            Model {
                context_window: Some(500_000),
                efforts: vec!["high".into()],
                ..Model::discovered("opus")
            },
            Model::discovered("sonnet"),
        ];
        all[0].discover(listed.clone(), Some("Anthropic".into()));
        all[2].discover(listed, Some("Anthropic".into()));
        let opus = |c: &Connection| {
            c.models
                .iter()
                .find(|m| m.id == "opus")
                .cloned()
                .expect("opus")
        };
        // What the person wrote wins; what they left alone is the host's.
        assert_eq!(
            (
                opus(&all[0]).alias.as_deref(),
                opus(&all[0]).context_window,
                opus(&all[0]).efforts
            ),
            (Some("Big"), Some(1_000_000), vec!["high".to_owned()])
        );
        assert_eq!(opus(&all[0]).origin, Origin::Discovered);
        assert_eq!(
            (opus(&all[2]).context_window, opus(&all[2]).efforts),
            (Some(200_000), vec!["low".to_owned()])
        );
        // A model the host never listed stays usable, after the listed ones, with nothing made up.
        let order: Vec<&str> = all[0].models.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(order, ["opus", "sonnet", "mine"]);
        let mine = &all[0].models[2];
        assert_eq!(
            (mine.origin, mine.context_window, mine.efforts.len()),
            (Origin::Configured, None, 0)
        );
        // A provider the person named stays; one nobody named is the host's, or unknown.
        assert_eq!(
            (all[2].kind, all[2].provider.as_deref()),
            (Kind::Custom, Some("Bedrock"))
        );
        assert_eq!(all[0].provider.as_deref(), Some("Anthropic"));
        assert_eq!(
            merged(vec![Connection::sign_in(None)], None)[0].provider,
            None
        );
        assert_eq!(
            Config::from_json(Some(&config.to_json())).expect("round trip"),
            config
        );
    }

    #[test]
    fn a_change_to_a_model_keeps_what_it_does_not_name_and_forgets_what_it_empties() {
        let written =
            ModelNote::from_json(&json!({ "alias": "Big", "efforts": ["low"] })).expect("a note");
        let renamed = written
            .changed(&json!({ "alias": "Bigger" }))
            .expect("a new alias");
        assert_eq!(
            (renamed.alias.as_deref(), renamed.efforts.as_deref()),
            (Some("Bigger"), Some(["low".to_owned()].as_slice()))
        );
        let emptied = renamed
            .changed(&json!({ "efforts": null }))
            .expect("no efforts");
        assert_eq!(
            (emptied.alias.as_deref(), emptied.efforts),
            (Some("Bigger"), None)
        );
    }

    #[test]
    fn a_name_is_measured_in_characters_whatever_the_language() {
        let name = "ن".repeat(TEXT_MAX);
        let note = ModelNote::from_json(&json!({ "alias": name })).expect("a name of 120 letters");
        assert_eq!(note.alias, Some(name.clone()));
        assert!(ModelNote::from_json(&json!({ "alias": format!("{name}ن") })).is_err());
    }

    #[test]
    fn a_credential_is_refused_as_a_plain_setting() {
        let refused = Config::from_json(Some(&json!({ "hosts": { "codex": { "connections": {
            "work": { "environment": { "OPENAI_API_KEY": "sk-not-here" } }
        } } } })))
        .expect_err("refused");
        assert!(
            refused.contains("keychain") && !refused.contains("sk-not-here"),
            "{refused}"
        );
    }
}
