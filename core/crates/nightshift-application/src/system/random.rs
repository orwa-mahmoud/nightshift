//! Numbers nobody can guess, and numbers that only need to differ.

use super::ports;

/// Fill `bytes` with what nobody can guess.
///
/// # Errors
/// The system's random source cannot be read.
pub fn secret(bytes: &mut [u8]) -> Result<(), String> {
    ports().random.secret(bytes)
}

/// A number that differs from call to call.
#[must_use]
pub fn number() -> u64 {
    ports().random.number()
}
