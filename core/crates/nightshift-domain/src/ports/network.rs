//! What is fetched from the network.

use std::io;
use std::net::SocketAddr;
use std::path::Path;
use std::time::Duration;

/// The network.
pub trait Network: Send + Sync {
    /// Download `url` to the file `to`.
    ///
    /// # Errors
    /// It could not be downloaded, in words for the person who asked.
    fn download(&self, url: &str, to: &Path) -> Result<(), String>;
    /// What `url` answers, at most `limit` bytes of it, within `time`.
    ///
    /// # Errors
    /// It was not answered, in words for the person who asked.
    fn fetch(&self, url: &str, time: Duration, limit: usize) -> Result<Vec<u8>, String>;
    /// Send `asked` to a program that listens on this computer and read at most `limit` bytes of its
    /// answer, until it has said enough for `heard` or the time is over.
    ///
    /// # Errors
    /// Nothing listens there, or it does not answer.
    fn ask(
        &self,
        at: SocketAddr,
        asked: &[u8],
        time: Duration,
        limit: usize,
        heard: &dyn Fn(&[u8]) -> bool,
    ) -> io::Result<Vec<u8>>;
}
