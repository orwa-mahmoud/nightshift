//! Asking what is on the network, and what listens on this computer.

use std::io;
use std::net::SocketAddr;
use std::time::Duration;

use super::ports;

/// What `url` answers, at most `limit` bytes of it, within `time`.
///
/// # Errors
/// It was not answered, in words for the person who asked.
pub fn fetch(url: &str, time: Duration, limit: usize) -> Result<Vec<u8>, String> {
    ports().network.fetch(url, time, limit)
}

/// Send `asked` to the program that listens at `at` and read at most `limit` bytes of its answer,
/// until it has said enough for `heard` or the time is over.
///
/// # Errors
/// Nothing listens there, or it does not answer.
pub fn ask(
    at: SocketAddr,
    asked: &[u8],
    (time, limit): (Duration, usize),
    heard: impl Fn(&[u8]) -> bool,
) -> io::Result<Vec<u8>> {
    ports().network.ask(at, asked, time, limit, &heard)
}
