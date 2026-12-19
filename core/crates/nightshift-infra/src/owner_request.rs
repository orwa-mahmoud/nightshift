//! Proof that the owner asked for a change of an armed shift's rules or deadline.
//!
//! Three places prove it. In a conversation of the project, the prompt hook keeps what the person
//! writes, and the guard, which the host tells which conversation and which agent makes a call,
//! passes a change only when a message there from the last hour names it; it then leaves a pass for
//! exactly that command, which the command uses up. In the app, the person's click leaves the same
//! pass. In a terminal, the command itself checks that no agent started it. Nothing else counts:
//! not a worker started without a person, a revival, an agent another agent started, or what a
//! file, a page or a tool printed. Where no proof is found the change is refused.
//!
//! This is hardening, not a sandbox. It cannot tell text the person typed from text they pasted,
//! nor what a message that names a rule wants done with it, so the shift log quotes the message
//! beside every change. An agent that may run any program as the person's own user can write these
//! files from a script, or start a process outside its own tree, and no check in that same user's
//! processes can stop it. On a host whose process the hook cannot find among its parents, a
//! conversation started without a person is told apart by Nightshift's own marks alone. On a host
//! that repeats the last message at every step, the same words sent twice count once.

use std::fs;
use std::io::{self, IsTerminal as _};
use std::path::{Path, PathBuf};

use nightshift_domain::owner_request::{self as domain, Heard};
use serde_json::{json, Value};

use crate::process::{self, Row};
use crate::site::Site;
use crate::{clock, hosts, write};

/// The variable that names the app's conversation an agent answers in, set by the app. The app
/// keeps the person's messages of such a conversation itself.
pub const CHAT_ENV: &str = "NIGHTSHIFT_CHAT";
/// How long a pass waits for its command, in seconds: a host may ask the person before it runs one.
const PASS_FOR: i64 = 10 * 60;
/// The variables that mark a process as a worker the runtime started, which no person answers.
const WORKER_MARKS: [&str; 3] = [
    "NIGHTSHIFT_REVIVAL",
    "NIGHTSHIFT_LEASE_NONCE",
    "NIGHTSHIFT_WORKER_MARK",
];
/// The long form of the flag the hosts' CLIs answer one request and exit with.
const PRINT_FLAG: &str = "--print";

/// Where a proven request came from, as the shift log says it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    pub said: String,
}

fn set(name: &str) -> bool {
    std::env::var_os(name).is_some_and(|v| !v.is_empty())
}

/// Whether this process belongs to a worker the runtime started without a person.
#[must_use]
pub fn unattended() -> bool {
    WORKER_MARKS.into_iter().any(set)
}

fn folder(site: &Site) -> io::Result<PathBuf> {
    let at = site.path("owner-requests").ok_or_else(|| {
        io::Error::other("this project's records are in an earlier layout; run ns migrate-state")
    })?;
    if fs::symlink_metadata(&at).is_ok_and(|m| m.file_type().is_symlink()) {
        return Err(io::Error::other(format!("{} is a link", at.display())));
    }
    Ok(at)
}

/// The file of `kind` for `name`, which may hold any text.
fn file(site: &Site, kind: &str, name: &str) -> io::Result<PathBuf> {
    let digest = nightshift_domain::punch::digest_bytes(name.as_bytes());
    Ok(folder(site)?.join(format!("{kind}-{}.json", &digest[..32])))
}

fn read(at: &Path) -> Option<Value> {
    if !crate::state_dir::is_plain_file(at) {
        return None;
    }
    serde_json::from_str(&fs::read_to_string(at).ok()?).ok()
}

fn heard(at: &Path) -> Vec<Heard> {
    read(at)
        .and_then(|v| {
            v.as_array()
                .map(|a| a.iter().filter_map(Heard::from_json).collect())
        })
        .unwrap_or_default()
}

/// The conversation a hook or a command of this process belongs to: the app's when the app
/// started its agent, else the host's `session`.
fn conversation(session: &str) -> String {
    std::env::var(CHAT_ENV)
        .ok()
        .filter(|id| !id.is_empty())
        .map_or_else(|| session.to_owned(), |id| chat(&id))
}

/// The name the app's conversation `id` is kept under.
#[must_use]
pub fn chat(id: &str) -> String {
    format!("chat {id}")
}

/// Keep a message the person wrote in `conversation`, with the others that still stand. `repeats`
/// says the host hands over the last message again at every step: the same words are then kept
/// with the time they first came.
///
/// # Errors
/// The records have no place for it, or it could not be written.
pub fn keep(site: &Site, conversation: &str, prompt: &str, repeats: bool) -> io::Result<()> {
    let Some(words) = domain::words_of(prompt).filter(|_| !conversation.is_empty()) else {
        return Ok(());
    };
    let now = clock::epoch_now();
    let at = file(site, "heard", conversation)?;
    let message = Heard::new(now, words);
    let mut all = heard(&at);
    if repeats && all.last().is_some_and(|last| last.text == message.text) {
        return Ok(());
    }
    all.retain(|h| h.stands(now));
    all.push(message);
    let dir = folder(site)?;
    fs::create_dir_all(&dir)?;
    forget_old(&dir);
    let all: Vec<Value> = all.iter().map(Heard::to_json).collect();
    write::replace_private(&at, &Value::Array(all).to_string())
}

/// Remove the messages and passes nothing can use any more.
fn forget_old(dir: &Path) {
    let old = |p: &Path| {
        fs::metadata(p)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|at| at.elapsed().ok())
            .is_some_and(|age| i64::try_from(age.as_secs()).is_ok_and(|s| s > domain::HEARD_FOR))
    };
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if old(&path) {
            if let Err(e) = write::drop_path(&path) {
                eprintln!("nightshift: {} was not removed: {e}", path.display());
            }
        }
    }
}

/// Keep the message a prompt hook was handed, unless no person wrote it: the hook of a worker, of
/// a conversation started to answer one request and exit, or of an agent another agent started.
/// The app keeps the messages of its own conversations.
///
/// # Errors
/// As [`keep`].
pub fn hear(site: &Site, host: &str, session: &str, prompt: &str) -> io::Result<()> {
    if unattended() || set(CHAT_ENV) || started_without_a_person(host) {
        return Ok(());
    }
    let repeats = hosts::field(host, "PROMPT_REPEATS").as_deref() == Some("1");
    keep(site, session, prompt, repeats)
}

/// Every host's program, by the names its process may carry.
fn agents() -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for host in hosts::names() {
        out.push(host.to_owned());
        out.extend(hosts::field(host, "BIN").filter(|b| !b.is_empty()));
    }
    out
}

/// This process's parents, nearest first; empty when the system cannot say.
fn parents() -> Vec<Row> {
    let table = process::table().unwrap_or_default();
    let mut out: Vec<Row> = Vec::new();
    let mut pid = std::process::id();
    while let Some(row) = table.iter().find(|r| r.pid == pid) {
        if out.iter().any(|seen| seen.pid == row.pid) {
            break;
        }
        out.push(row.clone());
        pid = row.parent;
    }
    out.into_iter().skip(1).collect()
}

/// Whether the host process above this hook was started to answer one request and exit, or by
/// another agent. A host process that cannot be found says nothing.
fn started_without_a_person(host: &str) -> bool {
    let above = parents();
    let own = [
        host.to_owned(),
        hosts::field(host, "BIN").unwrap_or_default(),
    ];
    let Some(at) = above.iter().position(|r| own.contains(&r.name)) else {
        return false;
    };
    let line = process::command_line(&above[at].pid.to_string()).unwrap_or_default();
    one_request(&line, &hosts::field(host, "ASK_ARGS").unwrap_or_default())
        || started_by_an_agent(&above[at..], &agents())
}

/// Whether the command line `line` runs a CLI for one request, which `ask` shows how to make.
fn one_request(line: &str, ask: &str) -> bool {
    let Some(flag) = ask.split_whitespace().next() else {
        return false;
    };
    line.split_whitespace()
        .skip(1)
        .any(|word| word == flag || word == PRINT_FLAG)
}

/// Whether an agent stands above the first of `chain` with another program between them: a host
/// that starts itself again through its own launcher is one agent.
fn started_by_an_agent(chain: &[Row], agents: &[String]) -> bool {
    chain
        .iter()
        .skip_while(|r| agents.contains(&r.name))
        .any(|r| agents.contains(&r.name))
}

/// Whether this command was typed by a person in a terminal no agent runs in.
fn typed_by_a_person() -> bool {
    let marked = hosts::names().into_iter().any(|host| {
        hosts::field(host, "AGENT_SHELL_ENV")
            .unwrap_or_default()
            .split_whitespace()
            .any(set)
    });
    if marked || set(CHAT_ENV) || !io::stdin().is_terminal() {
        return false;
    }
    let (above, agents) = (parents(), agents());
    // A table that cannot be read proves nothing.
    !above.is_empty() && !above.iter().any(|r| agents.contains(&r.name))
}

/// What a call needs and does not have.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Missing {
    /// The call comes from an agent no person talks to.
    Person,
    /// No message in the conversation names the change.
    Message,
}

/// Give `call`, made in `session`, a pass when a message of the owner's there names it. `agent` is
/// the id the host gives an agent the conversation's own agent started, empty for that one itself.
///
/// # Errors
/// What is missing, or the pass that could not be written.
pub fn pass(
    site: &Site,
    session: &str,
    agent: &str,
    call: &[String],
) -> io::Result<Result<(), Missing>> {
    if unattended() || !agent.is_empty() {
        return Ok(Err(Missing::Person));
    }
    let conversation = conversation(session);
    let now = clock::epoch_now();
    let found = heard(&file(site, "heard", &conversation)?)
        .into_iter()
        .rev()
        .find(|h| h.stands(now) && domain::names_change(&h.text, call));
    let Some(message) = found else {
        return Ok(Err(Missing::Message));
    };
    let said = format!(
        "the owner wrote \"{}\" in conversation {conversation}",
        domain::quoted(&message.text)
    );
    leave(site, call, &said).map(Ok)
}

/// Give `call` a pass for the person's own click in the app.
///
/// # Errors
/// The pass could not be written.
pub fn clicked(site: &Site, call: &[String]) -> io::Result<()> {
    leave(site, call, "the owner changed it in the app")
}

fn pass_file(site: &Site, call: &[String]) -> io::Result<PathBuf> {
    file(site, "pass", &json!(call).to_string())
}

fn leave(site: &Site, call: &[String], said: &str) -> io::Result<()> {
    let at = pass_file(site, call)?;
    fs::create_dir_all(folder(site)?)?;
    let pass = json!({ "until": clock::epoch_now() + PASS_FOR, "said": said });
    write::replace_private(&at, &pass.to_string())
}

/// Use up the pass left for `call`, once: of two commands that race for it, one gets it.
fn take(site: &Site, call: &[String]) -> io::Result<Option<Request>> {
    let at = pass_file(site, call)?;
    let mine = at.with_extension(format!("taken.{}", std::process::id()));
    match fs::rename(&at, &mine) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        moved => moved?,
    }
    let pass = read(&mine);
    write::drop_path(&mine)?;
    Ok(pass.and_then(|p| {
        let until = p.get("until")?.as_i64()?;
        let said = p.get("said")?.as_str()?.to_owned();
        (clock::epoch_now() <= until).then_some(Request { said })
    }))
}

/// The owner's request for `call`, from its pass or from the person's own terminal.
///
/// # Errors
/// Why the change is refused, and how the owner asks for it.
pub fn proven(site: &Site, call: &[String]) -> Result<Request, String> {
    if unattended() {
        return Err(refusal(Missing::Person, call));
    }
    if let Some(request) =
        take(site, call).map_err(|e| format!("the request cannot be read: {e}"))?
    {
        return Ok(request);
    }
    if typed_by_a_person() {
        return Ok(Request {
            said: "the owner typed it in a terminal".to_owned(),
        });
    }
    Err(refusal(Missing::Message, call))
}

/// `call` as a person types it after the launcher.
#[must_use]
pub fn spelled(call: &[String]) -> String {
    let plain = |w: &str| {
        !w.is_empty()
            && w.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_.:/+,@%=".contains(&b))
    };
    let words: Vec<String> = call
        .iter()
        .map(|w| {
            if plain(w) {
                w.clone()
            } else {
                format!("'{}'", w.replace('\'', "'\\''"))
            }
        })
        .collect();
    format!("ns {}", words.join(" "))
}

/// Why `call` is refused, and how the owner asks for it.
#[must_use]
pub fn refusal(missing: Missing, call: &[String]) -> String {
    let why = match missing {
        Missing::Person => "only the owner's own request changes an armed shift's rules or deadline, and no person answers this agent".to_owned(),
        Missing::Message => format!(
            "only the owner's own request changes an armed shift's rules or deadline, and no message of the owner's in this conversation from the last hour names {}",
            match call {
                [verb, rule, ..] if verb == domain::SET_RULE => rule.as_str(),
                _ => "the deadline or the hours to add",
            }
        ),
    };
    format!(
        "{why}. Nothing was changed. The owner asks for it by name in a conversation of the project, changes it in the app, or runs this in a terminal of their own: {}",
        spelled(call)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(pid: u32, name: &str) -> Row {
        Row {
            pid,
            parent: pid + 1,
            cpu: None,
            name: name.to_owned(),
        }
    }

    #[test]
    fn a_cli_started_for_one_request_or_by_another_agent_is_told_from_a_persons() {
        assert!(one_request("claude --model x -p hi", "-p @PROMPT@"));
        assert!(one_request("claude --print hi", "-p @PROMPT@"));
        assert!(one_request(
            "codex exec hi",
            "exec --skip-git-repo-check @PROMPT@"
        ));
        assert!(!one_request(
            "claude --input-format stream-json",
            "-p @PROMPT@"
        ));
        let agents = ["claude".to_owned(), "codex".to_owned()];
        let chain = |names: &[&str]| -> Vec<Row> {
            names.iter().zip(10..).map(|(n, pid)| row(pid, n)).collect()
        };
        assert!(!started_by_an_agent(
            &chain(&["claude", "zsh", "login"]),
            &agents
        ));
        assert!(!started_by_an_agent(
            &chain(&["claude", "claude", "zsh"]),
            &agents
        ));
        assert!(started_by_an_agent(
            &chain(&["codex", "zsh", "claude"]),
            &agents
        ));
    }

    #[test]
    fn a_command_is_spelled_so_a_shell_reads_it_back() {
        let call = ["set-rule", "forbiddenCommands", "git push|it's"].map(str::to_owned);
        assert_eq!(
            spelled(&call),
            r"ns set-rule forbiddenCommands 'git push|it'\''s'"
        );
    }
}
