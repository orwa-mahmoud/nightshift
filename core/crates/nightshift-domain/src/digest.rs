//! SHA-256 as text, the one way the records write a digest.

use std::fmt::Write as _;

use sha2::{Digest as _, Sha256};

/// `bytes` in lower-case hex.
#[must_use]
pub fn hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        crate::put!(out, "{byte:02x}");
    }
    out
}

/// The SHA-256 of `bytes`, as 64 lower-case hex characters.
#[must_use]
pub fn sha256_hex(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}
