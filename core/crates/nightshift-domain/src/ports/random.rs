//! Numbers nobody can guess, and numbers that only need to differ.

/// The system's source of randomness.
pub trait Random: Send + Sync {
    /// Fill `bytes` so that nobody can guess them.
    ///
    /// # Errors
    /// The system's source cannot be read.
    fn secret(&self, bytes: &mut [u8]) -> Result<(), String>;
    /// A number for a name, unlike the last one.
    fn number(&self) -> u64;
}
