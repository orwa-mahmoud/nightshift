//! Where a person's keys are kept.

use super::ports;

/// Whether a saved key outlasts the process.
#[must_use]
pub fn persists() -> bool {
    ports().secrets.persists()
}

/// Whether a keychain answers.
///
/// # Errors
/// None does; the platform's own words.
pub fn available() -> Result<(), String> {
    ports().secrets.available()
}

/// The key saved for `account`, if one is.
///
/// # Errors
/// The keychain cannot be read.
pub fn read(account: &str) -> Result<Option<String>, String> {
    ports().secrets.read(account)
}

/// Save `secret` as the key for `account`, in place of any earlier one.
///
/// # Errors
/// The keychain cannot be written.
pub fn save(account: &str, secret: &str) -> Result<(), String> {
    ports().secrets.save(account, secret)
}

/// Remove the key for `account`; none saved is already removed.
///
/// # Errors
/// The keychain cannot be written.
pub fn remove(account: &str) -> Result<(), String> {
    ports().secrets.remove(account)
}
