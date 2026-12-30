//! The adapter for the system's source of randomness.

use std::collections::hash_map::RandomState;
use std::hash::BuildHasher as _;

use nightshift_domain::ports::random::Random;

/// The operating system's own source.
pub struct SystemRandom;

impl Random for SystemRandom {
    fn secret(&self, bytes: &mut [u8]) -> Result<(), String> {
        getrandom::fill(bytes)
            .map_err(|e| format!("the system's random source cannot be read: {e}"))
    }

    fn number(&self) -> u64 {
        RandomState::new().hash_one(std::process::id())
    }
}
