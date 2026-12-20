//! The one app server a person has: how `ns ui` finds it, knows that it is theirs, and opens it
//! instead of starting another. The record of it is in the person's own folder, readable by them
//! alone. A start holds the launch lock until its server is on record, so two at once make one.
//!
//! Nothing secret goes to whatever answers on the recorded port until it has proved that it holds
//! the key: it digests a fresh word and its own port under the key, which only the server that wrote
//! the record can do.

use std::fs::{File, OpenOptions, TryLockError};
use std::io::{ErrorKind, Read as _, Write as _};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use nightshift_application::app::contract::{self, value};
use nightshift_domain::keyed_digest;
use nightshift_infra::process::{self, Alive};

use crate::guard;

const RECORD: &str = "server.json";
const LOCK: &str = "server.lock";
/// The shape of the record; a start that meets another one does not guess what it says.
const FORMAT: u64 = 1;
/// What a proof is for, so it is worth nothing anywhere else.
const PURPOSE: &str = "nightshift-ui";
/// The longest word a caller may have proved, and the bytes of the one a start sends.
const WORD_MAX: usize = 128;
const WORD_BYTES: usize = 24;
/// How long the recorded server has to answer, for one try and in all.
const ONE_TRY: Duration = Duration::from_secs(2);
const ALL_TRIES: Duration = Duration::from_secs(6);
const PAUSE: Duration = Duration::from_millis(200);
/// The most of an answer that is read: a proof is far shorter.
const ANSWER_MAX: u64 = 16 * 1024;

/// A server on record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Instance {
    pub port: u16,
    pub key: String,
    /// Its process, and when that started, so another process with its number is told apart.
    pub pid: String,
    pub started: String,
    /// The core it runs, and the digest of the contract that core serves.
    pub core: String,
    pub contract: String,
}

impl Instance {
    /// This process as the server on `port` with `key`.
    #[must_use]
    pub fn this(port: u16, key: &str) -> Self {
        let pid = std::process::id().to_string();
        Self {
            port,
            key: key.to_owned(),
            started: process::start_time(&pid),
            pid,
            core: nightshift_application::CORE_VERSION.to_owned(),
            contract: contract::digest(),
        }
    }

    fn to_json(&self) -> Value {
        json!({
            "format": FORMAT, "port": self.port, "key": self.key, "pid": self.pid,
            "started": self.started, "core": self.core, "contract": self.contract,
        })
    }

    fn from_json(v: &Value) -> Option<Self> {
        let text = |name: &str| v[name].as_str().map(str::to_owned);
        Some(Self {
            port: u16::try_from(v["port"].as_u64()?).ok().filter(|p| *p > 0)?,
            key: text("key").filter(|k| !k.is_empty())?,
            pid: text("pid")?,
            started: text("started")?,
            core: text("core")?,
            contract: text("contract")?,
        })
    }
}

/// What a start finds where the person's server would be.
#[derive(Debug, PartialEq, Eq)]
pub enum Found {
    /// No server, or only the record of one that is gone.
    None,
    /// The person's own, which answers.
    Running(Instance),
    /// Another version's, which this one cannot open: why, and what to do.
    Incompatible(String),
    /// Its process is there and does not answer: what to do.
    Silent(String),
}

/// Held while a start looks for the server or makes it. The system lets it go when the process ends,
/// however it ends.
pub struct Launch {
    folder: PathBuf,
    _lock: File,
}

/// The digest a server answers the word `word` with: only a holder of `key` can make it, and it says
/// on which port that holder listens, so another program cannot pass the question on.
#[must_use]
pub fn proof(key: &str, word: &str, port: u16) -> String {
    let message = format!("{PURPOSE}\n{port}\n{word}");
    keyed_digest::hex(key.as_bytes(), message.as_bytes())
}

/// The server's answer to a start that asks it to prove itself; `None` for a word it does not take.
#[must_use]
pub fn answer(key: &str, word: &str, port: u16) -> Option<Value> {
    (!word.is_empty() && word.len() <= WORD_MAX).then(|| json!({ "proof": proof(key, word, port) }))
}

/// Whatever answered on a port.
#[derive(Debug, PartialEq, Eq)]
enum Told {
    Ours,
    /// It answered, and cannot hold the key.
    Stranger,
    Nothing,
}

/// Ask whatever listens on the recorded port to prove that it is `known`.
fn ask(known: &Instance) -> Result<Told, String> {
    let word = nightshift_infra::ids::secret(WORD_BYTES)
        .map(|b| nightshift_domain::base64::encode_url(&b))?;
    let exchange = || -> std::io::Result<Vec<u8>> {
        let at = SocketAddr::from((Ipv4Addr::LOCALHOST, known.port));
        let mut stream = TcpStream::connect_timeout(&at, ONE_TRY)?;
        stream.set_read_timeout(Some(ONE_TRY))?;
        stream.set_write_timeout(Some(ONE_TRY))?;
        let request = format!(
            "GET {}?word={word} HTTP/1.1\r\nHost: {}:{}\r\nConnection: close\r\n\r\n",
            value("API_PATHS", "instance"),
            guard::LOOPBACK,
            known.port
        );
        stream.write_all(request.as_bytes())?;
        let mut said = Vec::new();
        stream.take(ANSWER_MAX).read_to_end(&mut said)?;
        Ok(said)
    };
    let Ok(said) = exchange() else {
        return Ok(Told::Nothing);
    };
    if said.is_empty() {
        return Ok(Told::Nothing);
    }
    let wanted = proof(&known.key, &word, known.port);
    Ok(if String::from_utf8_lossy(&said).contains(&wanted) {
        Told::Ours
    } else {
        Told::Stranger
    })
}

/// Ask until it answers or its time is up.
fn asked(known: &Instance) -> Result<Told, String> {
    let until = Instant::now() + ALL_TRIES;
    loop {
        match ask(known)? {
            Told::Nothing if Instant::now() < until && is_there(known) != Alive::No => {
                std::thread::sleep(PAUSE);
            }
            told => return Ok(told),
        }
    }
}

fn is_there(known: &Instance) -> Alive {
    process::recorded(&known.pid, &known.started)
}

/// Whether only the person can have written the record at `path`.
#[cfg(unix)]
fn is_private(path: &Path) -> bool {
    use std::os::unix::fs::{MetadataExt as _, PermissionsExt as _};
    let owner = |p: &Path| std::fs::metadata(p).map(|m| m.uid());
    std::fs::symlink_metadata(path).is_ok_and(|m| {
        m.is_file()
            && m.permissions().mode().trailing_zeros() >= 6
            && path
                .parent()
                .is_some_and(|folder| owner(folder).is_ok_and(|uid| uid == m.uid()))
    })
}

/// On Windows the person's folder and the record's own access list keep others out.
#[cfg(not(unix))]
fn is_private(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|m| m.is_file())
}

impl Launch {
    /// Waits for any other start of the person's app in `folder` to finish, and holds the next one off.
    ///
    /// # Errors
    /// The folder or the lock cannot be used.
    pub fn begin(folder: &Path) -> Result<Self, String> {
        let file = folder.join(LOCK);
        let failed = |e: std::io::Error| format!("{} cannot be used: {e}", file.display());
        std::fs::create_dir_all(folder).map_err(failed)?;
        let lock = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(&file)
            .map_err(failed)?;
        match lock.try_lock() {
            Ok(()) => {}
            Err(TryLockError::WouldBlock) => {
                eprintln!("Waiting for another start of Nightshift to finish.");
                lock.lock().map_err(failed)?;
            }
            Err(TryLockError::Error(e)) => return Err(failed(e)),
        }
        Ok(Self {
            folder: folder.to_path_buf(),
            _lock: lock,
        })
    }

    fn record(&self) -> PathBuf {
        self.folder.join(RECORD)
    }

    /// The server on record, as it stands now.
    ///
    /// # Errors
    /// The record is there and cannot be read, or the system gives no random bytes.
    pub fn find(&self) -> Result<Found, String> {
        let file = self.record();
        let text = match std::fs::read_to_string(&file) {
            Ok(text) => text,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Found::None),
            Err(e) => return Err(format!("{} cannot be read: {e}", file.display())),
        };
        if !is_private(&file) {
            eprintln!(
                "ns ui: {} is not a file only you can change, so it is not used",
                file.display()
            );
            return Ok(Found::None);
        }
        let kept: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
        if kept["format"].as_u64().is_some_and(|f| f != FORMAT) {
            let (pid, started) = (
                kept["pid"].as_str().unwrap_or_default(),
                kept["started"].as_str().unwrap_or_default(),
            );
            return Ok(if process::recorded(pid, started) == Alive::Yes {
                Found::Incompatible(other_version(
                    kept["core"].as_str().unwrap_or("another version"),
                    pid,
                ))
            } else {
                Found::None
            });
        }
        let Some(known) = Instance::from_json(&kept) else {
            eprintln!("ns ui: {} does not read, so it is not used", file.display());
            return Ok(Found::None);
        };
        if is_there(&known) == Alive::No {
            return Ok(Found::None);
        }
        Ok(match asked(&known)? {
            Told::Ours if known.contract == contract::digest() => Found::Running(known),
            Told::Ours => Found::Incompatible(other_version(&known.core, &known.pid)),
            Told::Nothing if is_there(&known) == Alive::Yes => Found::Silent(format!(
                "Nightshift is running (process {}) and does not answer. End that process, then run ns ui again.",
                known.pid
            )),
            // Another program has the port now, or the server left while it was asked.
            Told::Stranger | Told::Nothing => Found::None,
        })
    }

    /// Put `now` on record for the starts to come, and let them go on.
    ///
    /// # Errors
    /// The record cannot be written.
    pub fn keep(self, now: &Instance) -> Result<(), String> {
        let file = self.record();
        nightshift_infra::write::replace_private(&file, &format!("{}\n", now.to_json()))
            .map_err(|e| format!("{} cannot be written: {e}", file.display()))
    }
}

/// What a start says of a server another version runs.
fn other_version(core: &str, pid: &str) -> String {
    format!(
        "Nightshift {core} is already running (process {pid}), and this is {} with other screens, so it cannot open that one. End that process, then run ns ui again; or run ns ui --isolated for a separate app.",
        nightshift_application::CORE_VERSION
    )
}

#[cfg(test)]
mod tests {
    use super::{answer, proof};

    #[test]
    fn a_proof_is_for_one_key_one_word_and_one_port() {
        let made = proof("key", "word", 4300);
        assert_ne!(made, proof("other", "word", 4300));
        assert_ne!(made, proof("key", "other", 4300));
        assert_ne!(made, proof("key", "word", 4301));
        assert!(answer("key", "", 4300).is_none());
        assert!(answer("key", &"w".repeat(129), 4300).is_none());
    }
}
