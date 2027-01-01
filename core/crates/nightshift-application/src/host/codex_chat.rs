//! A Codex conversation that lives in Codex itself, its app say, and not in a process Nightshift
//! started: whether it is open there, putting a message in its queue, which begins a turn in an open
//! conversation, and taking back a message no turn took. A message left in the queue of a closed
//! conversation would begin a turn whenever somebody opens it, so one that did nothing never stays.

use crate::system::fs;
use crate::system::process::{Child, Command, Run as _, Stdio};
use std::io;
use std::io::{BufRead as _, BufReader, Write as _};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

use nightshift_domain::said::Part;
use nightshift_domain::session_words::codex_identity_kind;
use serde_json::{json, Value};

use crate::host::accounts;
use crate::host::chat_wire::codex as wire;
use crate::host::conversation_size;
use crate::system::process;

/// How long Codex may take to answer one command or request.
const ANSWERS_WITHIN: Duration = Duration::from_secs(20);
/// The most of a command's answer that is kept, in bytes.
const ANSWER_KEPT: usize = 64 * 1024;

fn home() -> PathBuf {
    accounts::settings_folder("codex")
}

/// Whether `thread` is a conversation Codex can be asked for by its id.
fn named(thread: &str) -> bool {
    codex_identity_kind(thread) == "resumable"
}

/// The conversation `printed`, what `codex exec` wrote, says it began; `None` when it names none.
#[must_use]
pub fn begun(printed: &str) -> Option<&str> {
    printed
        .lines()
        .rev()
        .find_map(|line| line.strip_prefix("session id: "))
        .map(str::trim)
        .filter(|id| named(id))
}

/// Where Codex records the conversation `thread`; `None` when it has no record of it.
#[must_use]
pub fn rollout(thread: &str) -> Option<PathBuf> {
    named(thread)
        .then(|| conversation_size::codex_rollout(&home(), thread))
        .flatten()
}

/// Whether some Codex process has the conversation `thread` open: it holds the lock Codex keeps for
/// whoever writes the conversation. A lock file nobody holds is one that was left.
#[must_use]
pub fn is_open(thread: &str) -> bool {
    if !named(thread) {
        return false;
    }
    let lock = home()
        .join("thread-writer-locks")
        .join(format!("{thread}.lock"));
    let Ok(file) = fs::File::open(lock) else {
        return false;
    };
    // The lock, when it is free, is let go as the file closes.
    matches!(file.try_lock_shared(), Err(fs::TryLockError::WouldBlock))
}

fn codex(arguments: &[&str]) -> Command {
    let mut command = Command::new(crate::system::process::invocable("codex"));
    command.args(arguments);
    command
}

/// Put `message` in the queue of the conversation `thread`.
///
/// # Errors
/// Codex did not take it, in its own words.
pub fn queue(thread: &str, message: &str) -> Result<(), String> {
    let command = codex(&["queue", "--thread", thread, "--message", message]);
    let done = process::run_bounded(command, ANSWERS_WITHIN, ANSWER_KEPT)
        .map_err(|e| format!("codex could not be run: {e}"))?;
    if done.code == Some(0) {
        return Ok(());
    }
    if done.timed_out {
        return Err("codex queue did not answer".to_owned());
    }
    let said = String::from_utf8_lossy(&done.stderr);
    let said = said.lines().map(str::trim).rfind(|l| !l.is_empty());
    Err(said.map_or_else(
        || "codex queue failed and said nothing".to_owned(),
        str::to_owned,
    ))
}

/// Codex's app server, asked one thing after another.
struct Server {
    child: Child,
    input: Box<dyn std::io::Write + Send>,
    lines: Receiver<String>,
    asked: u64,
}

impl Server {
    /// Codex with its settings in `settings`, or the usual ones.
    fn start(settings: Option<&Path>) -> io::Result<Self> {
        let mut command = codex(&["app-server"]);
        if let Some((name, folder)) = accounts::variable("codex").zip(settings) {
            command.env(name, folder);
        }
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let gone = || io::Error::other("its pipes are closed");
        let input = child.stdin.take().ok_or_else(gone)?;
        let output = child.stdout.take().ok_or_else(gone)?;
        let (tell, lines) = mpsc::channel();
        std::thread::spawn(move || {
            for line in BufReader::new(output).lines().map_while(Result::ok) {
                if tell.send(line).is_err() {
                    return;
                }
            }
        });
        let mut server = Self {
            child,
            input,
            lines,
            asked: 0,
        };
        server.ask(wire::initialize)?;
        server.say(&wire::initialized())?;
        Ok(server)
    }

    fn say(&mut self, message: &Value) -> io::Result<()> {
        writeln!(self.input, "{message}")?;
        self.input.flush()
    }

    /// The result of the request `of` makes with the id it is given.
    fn ask(&mut self, of: impl FnOnce(u64) -> Value) -> io::Result<Value> {
        self.asked += 1;
        let id = self.asked;
        self.say(&of(id))?;
        let until = crate::system::clock::instant() + ANSWERS_WITHIN;
        loop {
            let left = until.saturating_duration_since(crate::system::clock::instant());
            let line = self
                .lines
                .recv_timeout(left)
                .map_err(|_| io::Error::other("it did not answer"))?;
            let Ok(mut answer) = serde_json::from_str::<Value>(&line) else {
                continue;
            };
            if answer["id"] != json!(id) || answer.get("method").is_some() {
                continue;
            }
            if let Some(why) = answer.pointer("/error/message").and_then(Value::as_str) {
                return Err(io::Error::other(why.to_owned()));
            }
            return Ok(answer["result"].take());
        }
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        if let Err(e) = self.child.kill().and_then(|()| self.child.wait()) {
            eprintln!("nightshift: codex app-server was not ended: {e}");
        }
    }
}

/// What was said in the conversation `thread` of the Codex with its settings in `settings`: the part
/// before the place `before`, or the last one. Codex reads its own record, packed or not, and changes
/// nothing of it.
///
/// # Errors
/// Codex could not be asked, or does not give the conversation.
pub fn said(thread: &str, settings: &Path, before: Option<&str>) -> io::Result<Part> {
    let mut server = Server::start(Some(settings))?;
    let page = server.ask(|id| wire::items(id, thread, &json!(before)))?;
    let listed = page["data"].as_array().into_iter().flatten().rev();
    Ok(Part {
        events: listed.flat_map(wire::listed_events).collect(),
        before: page["nextCursor"].as_str().map(str::to_owned),
    })
}

/// What a queued message says, as one text.
fn text_of(queued: &Value) -> String {
    queued["input"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|part| part["text"].as_str())
        .collect()
}

/// Take every message that says `message` back out of the queue of the conversation `thread`, so no
/// turn begins with it any more. How many there were: none means that a turn took it.
///
/// # Errors
/// Codex could not be asked, or did not give one back.
pub fn withdraw(thread: &str, message: &str) -> io::Result<usize> {
    let mut server = Server::start(None)?;
    let mut ids = Vec::new();
    let mut cursor = Value::Null;
    loop {
        let page = server.ask(|id| {
            json!({ "id": id, "method": "thread/queue/list", "params": { "threadId": thread, "cursor": cursor } })
        })?;
        let ours = page["data"].as_array().into_iter().flatten();
        ids.extend(
            ours.filter(|queued| text_of(queued) == message)
                .filter_map(|queued| queued["id"].as_str().map(str::to_owned)),
        );
        cursor = page["nextCursor"].clone();
        if !cursor.is_string() {
            break;
        }
    }
    let mut taken = 0;
    for queued in &ids {
        let answer = server.ask(|id| {
            json!({ "id": id, "method": "thread/queue/delete", "params": { "threadId": thread, "queuedSubmissionId": queued } })
        })?;
        taken += usize::from(answer["deleted"] == json!(true));
    }
    Ok(taken)
}
