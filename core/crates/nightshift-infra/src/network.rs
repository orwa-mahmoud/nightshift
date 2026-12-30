//! The adapter for the network: `curl` for what is published, a plain connection for a program that
//! listens on this computer.

use std::io::{self, Read as _, Write as _};
use std::net::{SocketAddr, TcpStream};
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

use nightshift_domain::ports::network::Network;
use nightshift_domain::ports::programs::Finished;

const CONNECT_SECONDS: &str = "10";
const DOWNLOAD_TIME: Duration = Duration::from_mins(5);
/// How much longer than it was told `curl` is given to end by itself.
const CURL_ENDS: Duration = Duration::from_secs(10);
/// The most that `curl` is heard to say of a download.
const CURL_SAID: usize = 64 * 1024;

/// The network, through `curl`.
pub struct Curl;

/// Run `curl` for `url` with the arguments `more`; `undone` says what was not done when it cannot start.
fn curl(
    url: &str,
    more: impl FnOnce(&mut Command),
    (time, limit): (Duration, usize),
    undone: &str,
) -> Result<Finished, String> {
    let mut curl = Command::new("curl");
    curl.args(["-fsSL", "--connect-timeout", CONNECT_SECONDS, "--max-time"])
        .arg(time.as_secs().to_string());
    more(&mut curl);
    curl.arg(url);
    crate::process::run_bounded(curl, time + CURL_ENDS, limit)
        .map_err(|e| format!("curl could not start, so {url} was not {undone}: {e}"))
}

fn said(done: &Finished) -> String {
    String::from_utf8_lossy(&done.stderr).trim().to_owned()
}

impl Network for Curl {
    fn download(&self, url: &str, to: &Path) -> Result<(), String> {
        let into = |curl: &mut Command| {
            curl.arg("-o").arg(to);
        };
        let done = curl(url, into, (DOWNLOAD_TIME, CURL_SAID), "downloaded")?;
        if done.code == Some(0) {
            return Ok(());
        }
        Err(if done.timed_out {
            format!("could not download {url}: it did not finish in time")
        } else {
            format!("could not download {url}: {}", said(&done))
        })
    }

    fn fetch(&self, url: &str, time: Duration, limit: usize) -> Result<Vec<u8>, String> {
        let done = curl(url, |_| {}, (time, limit), "read")?;
        if done.code != Some(0) {
            return Err(format!("{url} was not read: {}", said(&done)));
        }
        Ok(done.stdout)
    }

    fn ask(
        &self,
        at: SocketAddr,
        asked: &[u8],
        time: Duration,
        limit: usize,
        heard: &dyn Fn(&[u8]) -> bool,
    ) -> io::Result<Vec<u8>> {
        let mut stream = TcpStream::connect_timeout(&at, time)?;
        stream.set_read_timeout(Some(time))?;
        stream.set_write_timeout(Some(time))?;
        stream.write_all(asked)?;
        let (mut answer, mut part) = (Vec::new(), [0; 2048]);
        let end = Instant::now() + time;
        while answer.len() < limit && Instant::now() < end {
            let read = stream.read(&mut part)?;
            answer.extend_from_slice(&part[..read]);
            if read == 0 || heard(&answer) {
                break;
            }
        }
        answer.truncate(limit);
        Ok(answer)
    }
}
