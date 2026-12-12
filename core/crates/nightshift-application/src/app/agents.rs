//! The agents on the person's computer, and the API keys the person gives them. A key lives in the
//! system keychain and leaves it only as the environment of that agent's own CLI.

use super::contract::{value, values};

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
