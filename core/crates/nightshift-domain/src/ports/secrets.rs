//! Where a person's keys are kept: the system's own keychain.

/// The keychain.
pub trait Secrets: Send + Sync {
    /// Whether what is saved outlives the program.
    fn persists(&self) -> bool;
    /// Whether the keychain can be opened.
    ///
    /// # Errors
    /// It cannot, in the system's words.
    fn available(&self) -> Result<(), String>;
    /// The secret kept for `account`, if one is.
    ///
    /// # Errors
    /// The keychain cannot be read.
    fn read(&self, account: &str) -> Result<Option<String>, String>;
    /// Keep a secret for `account`, in place of an earlier one.
    ///
    /// # Errors
    /// The keychain refuses.
    fn save(&self, account: &str, secret: &str) -> Result<(), String>;
    /// Forget the secret of `account`. None there is fine.
    ///
    /// # Errors
    /// The keychain refuses.
    fn remove(&self, account: &str) -> Result<(), String>;
}
