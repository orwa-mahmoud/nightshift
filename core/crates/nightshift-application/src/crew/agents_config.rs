//! What a person configured about agents: connections of their own, models added by hand, aliases,
//! a model's window and capabilities, each host's default connection and what a schedule runs on.
//! One file in the person's Nightshift folder, read by the plugin, the command line and the app.
//! It holds no credential: a connection's key lives in the keychain.

use std::path::PathBuf;

use nightshift_domain::agent_identity::{Config, API_KEY};

/// The file's name inside the person's Nightshift folder.
const FILE: &str = "agents.json";

/// Where the configuration is kept; `None` when the person has no Nightshift folder.
#[must_use]
pub fn path() -> Option<PathBuf> {
    crate::project::paths::user_folder().map(|f| f.join(FILE))
}

/// The configuration; empty when none was written.
///
/// # Errors
/// The file cannot be read or is not a configuration, naming the file and what is wrong.
pub fn read() -> Result<Config, String> {
    let Some(file) = path() else {
        return Ok(Config::default());
    };
    let text = match crate::system::fs::read_to_string(&file) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Config::default()),
        Err(e) => return Err(format!("{} could not be read: {e}", file.display())),
    };
    let doc: serde_json::Value = serde_json::from_str(&text).map_err(|e| {
        format!(
            "{} is not JSON ({e}): fix it, or move it aside to start again",
            file.display()
        )
    })?;
    Config::from_json(Some(&doc)).map_err(|why| {
        format!(
            "{} cannot be used: {why}. Fix it, or move it aside to start again",
            file.display()
        )
    })
}

/// The configuration, or an empty one when the file cannot be used; the reason goes to the error
/// stream, so a probe still answers.
#[must_use]
pub fn read_or_empty() -> Config {
    read().unwrap_or_else(|e| {
        eprintln!("ns: {e}");
        Config::default()
    })
}

/// How a record names the connection `id` of `host`; `None` for one that a seat which names none
/// runs on too.
#[must_use]
pub fn told(host: &str, id: &str) -> Option<String> {
    let config = read_or_empty();
    config.host(host).cloned().unwrap_or_default().told(id)
}

/// Keep `config`, in place of what was kept.
///
/// # Errors
/// No Nightshift folder, or the file cannot be written.
pub fn write(config: &Config) -> Result<(), String> {
    let file = path().ok_or("no per-user folder for the agents configuration: set HOME")?;
    if let Some(dir) = file.parent() {
        crate::system::fs::create_dir_all(dir)
            .map_err(|e| format!("{} could not be made: {e}", dir.display()))?;
    }
    let text = serde_json::to_string_pretty(&config.to_json())
        .map_err(|e| format!("the agents configuration could not be written as JSON: {e}"))?;
    crate::system::write::replace_private(&file, &format!("{text}\n"))
        .map_err(|e| format!("{} could not be written: {e}", file.display()))
}

/// The keychain account that holds the key of `connection` on `host`. A host's API-key connection
/// keeps the account keys were saved under before connections were named.
#[must_use]
pub fn key_account(host: &str, connection: &str) -> String {
    if connection == API_KEY {
        host.to_owned()
    } else {
        format!("{host}/{connection}")
    }
}
