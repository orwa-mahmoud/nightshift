//! The operating system's keychain, where the app keeps the API keys a person gives their agents:
//! the macOS Keychain, the Windows Credential Manager, the secret service on Linux. Every key is
//! filed under one service, by the agent's name, and by the agent and the connection for a
//! connection the person added.
//!
//! `NIGHTSHIFT_KEYCHAIN=memory` keeps keys in the process's memory instead, gone when it exits:
//! for a computer with no keychain service, and for a start that must not touch a person's keychain.

use std::sync::LazyLock;

use keyring_core::{Entry, Error};
use nightshift_domain::ports::secrets::Secrets;

/// The service every saved key is filed under.
const SERVICE: &str = "nightshift-agents";
/// The account a first look reads to learn whether a keychain answers at all.
const PROBE_ACCOUNT: &str = "keychain-check";

/// The variable that names another store than the platform's, and the store it can name.
const STORE_ENV: &str = "NIGHTSHIFT_KEYCHAIN";
const MEMORY_STORE: &str = "memory";

/// The platform's store set as the default, once; why not, when there is none.
static STORE: LazyLock<Result<(), String>> = LazyLock::new(|| {
    if std::env::var(STORE_ENV).is_ok_and(|kind| kind == MEMORY_STORE) {
        let store = keyring_core::mock::Store::new().map_err(|e| e.to_string())?;
        keyring_core::set_default_store(store);
        return Ok(());
    }
    #[cfg(target_os = "macos")]
    let store = apple_native_keyring_store::keychain::Store::new();
    #[cfg(windows)]
    let store = windows_native_keyring_store::Store::new();
    #[cfg(all(unix, not(target_os = "macos")))]
    let store = zbus_secret_service_keyring_store::Store::new();
    let store = store.map_err(|e| e.to_string())?;
    keyring_core::set_default_store(store);
    Ok(())
});

/// Whether a saved key outlasts the process: false when `NIGHTSHIFT_KEYCHAIN=memory` keeps keys
/// in memory alone.
fn persists() -> bool {
    std::env::var(STORE_ENV).map_or(true, |kind| kind != MEMORY_STORE)
}

fn entry(account: &str) -> Result<Entry, String> {
    STORE.clone()?;
    Entry::new(SERVICE, account).map_err(|e| e.to_string())
}

/// Whether a keychain answers; why not, when none does (a headless Linux has none running).
///
/// # Errors
/// No keychain answers; the platform's own words.
fn available() -> Result<(), String> {
    match entry(PROBE_ACCOUNT)?.get_password() {
        Ok(_) | Err(Error::NoEntry) => Ok(()),
        Err(e) => Err(e.to_string()),
    }
}

/// The key saved for `account`, if one is.
///
/// # Errors
/// The keychain cannot be read.
fn read(account: &str) -> Result<Option<String>, String> {
    match entry(account)?.get_password() {
        Ok(key) => Ok(Some(key)),
        Err(Error::NoEntry) => Ok(None),
        Err(e) => Err(format!(
            "reading the {account} key from the keychain failed: {e}"
        )),
    }
}

/// Save `secret` as the key for `account`, in place of any earlier one.
///
/// # Errors
/// The keychain cannot be written.
fn save(account: &str, secret: &str) -> Result<(), String> {
    entry(account)?
        .set_password(secret)
        .map_err(|e| format!("saving the {account} key in the keychain failed: {e}"))
}

/// Remove the key for `account`; none saved is already removed.
///
/// # Errors
/// The keychain cannot be written.
fn remove(account: &str) -> Result<(), String> {
    match entry(account)?.delete_credential() {
        Ok(()) | Err(Error::NoEntry) => Ok(()),
        Err(e) => Err(format!(
            "removing the {account} key from the keychain failed: {e}"
        )),
    }
}

/// The adapter for a person's keys: the keychain.
pub struct Keychain;

impl Secrets for Keychain {
    fn persists(&self) -> bool {
        persists()
    }

    fn available(&self) -> Result<(), String> {
        available()
    }

    fn read(&self, account: &str) -> Result<Option<String>, String> {
        read(account)
    }

    fn save(&self, account: &str, secret: &str) -> Result<(), String> {
        save(account, secret)
    }

    fn remove(&self, account: &str) -> Result<(), String> {
        remove(account)
    }
}
