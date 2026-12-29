//! Proof that the owner asked for a change of an armed shift's rules or deadline.
//!
//! Three places prove it. In a conversation of the project, the prompt hook keeps what the person
//! writes, and the guard, which the host tells which conversation and which agent makes a call,
//! passes a change when the whole of the person's latest message asks for it, or is a yes to the
//! question that named it, put last to them since; every other change waits for that answer. The
//! guard leaves a pass for exactly that change, which the command uses up. In the app, the person's
//! click leaves the same pass. In a terminal, the command itself checks that a person's own shell
//! ran it. Nothing else counts: not a worker started without a person, a revival, an agent another
//! agent started, or what a file, a page or a tool printed. Where no proof is found the change is
//! refused.
//!
//! This is hardening, not a sandbox. An agent runs as the person's own user, and no system this runs
//! on tells the two apart for certain. The guard refuses a command that feeds the hook as far as it
//! can be read. The hook takes a message only when no shell stands above it but the host's own launch
//! of it. A shell that turns itself into the hook leaves no trace there, and is told by the host's
//! record of the conversation: a message changes something only when that record holds it as the
//! person's own line. A host that keeps no such record, or none that can be read, leaves that last
//! gap open, and a bare yes proves nothing there, for nothing shows what it was to. A terminal counts
//! when an interactive shell ran the command and neither an agent nor a program left without its
//! parent stands above it. An agent set on it can still get past all of them: by writing these files
//! or the host's record from a script, by starting a process that hides where it came from, or by
//! typing into a terminal the person left open. On Windows a hook's encoded launch is taken as it is.
//! The shift log therefore quotes the owner's words beside every change. On a host that repeats the
//! last message at every step, the same words sent twice in a row count once.

mod host_record;
mod in_app;
mod who_typed;

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::io;
use std::path::{Path, PathBuf};

use nightshift_domain::owner_request::{
    self as domain, Change, Conversation, Heard, Later, Proposal, Since,
};
use nightshift_domain::owner_words;
use nightshift_domain::owner_words::Place;
use serde_json::{json, Value};

use crate::host::hosts;
use crate::host::limits;
use crate::project::site::Site;
use crate::rules::rule_change;
use crate::system::clock;
use crate::system::lock::PidLock;
use crate::system::write;
use host_record::{agent_wrote, in_record, RECORD_TAIL};
use who_typed::{parents, started_by_the_host, started_without_a_person, typed_by_a_person};

pub use in_app::{answered_in_app, put_in_app, wait_in_app, waiting_in_app, InApp};

/// The variable that names the app's conversation an agent answers in, set by the app. The app
/// keeps the person's messages of such a conversation itself.
pub const CHAT_ENV: &str = "NIGHTSHIFT_CHAT";

/// What a message opens with that the watchman, and no person, put into the owner's conversation.
pub const WATCHMAN: &str = "[Nightshift watchman]";

/// How long a pass waits for its command, in seconds: a host may ask the person before it runs one.
const PASS_FOR: i64 = 10 * 60;

/// How often the records' own lock is tried, a fifth of a second apart.
const LOCK_TRIES: u32 = 25;

/// The variables that mark a process as a worker the runtime started, which no person answers.
const WORKER_MARKS: [&str; 3] = [
    "NIGHTSHIFT_REVIVAL",
    "NIGHTSHIFT_LEASE_NONCE",
    "NIGHTSHIFT_WORKER_MARK",
];

/// Where a proven request came from, as the shift log says it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    pub said: String,
    /// The pass it came with, to leave again when the change could not be made.
    pass: Option<Value>,
}

fn set(name: &str) -> bool {
    crate::system::env::var_os(name).is_some_and(|v| !v.is_empty())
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
    if at.is_link() {
        return Err(io::Error::other(format!("{} is a link", at.display())));
    }
    Ok(at)
}

/// The file of `kind` for `name`, which may hold any text.
fn file(site: &Site, kind: &str, name: &str) -> io::Result<PathBuf> {
    let digest = nightshift_domain::digest::sha256_hex(name.as_bytes());
    Ok(folder(site)?.join(format!("{kind}-{}.json", &digest[..32])))
}

fn read(at: &Path) -> Option<Value> {
    if !crate::project::state_dir::is_plain_file(at) {
        return None;
    }
    serde_json::from_str(&fs::read_to_string(at).ok()?).ok()
}

/// The app's conversation this process's agent answers in; `None` when the app did not start it.
#[must_use]
pub fn app_conversation() -> Option<String> {
    crate::system::env::var(CHAT_ENV)
        .ok()
        .filter(|id| !id.is_empty())
}

/// The conversation a hook or a command of this process belongs to: the app's when the app
/// started its agent, else the host's `session`.
fn conversation(session: &str) -> String {
    app_conversation().map_or_else(|| session.to_owned(), |id| chat(&id))
}

/// The name the app's conversation `id` is kept under.
#[must_use]
pub fn chat(id: &str) -> String {
    format!("chat {id}")
}

/// The shifts now armed, each with what tells it from a later shift of its name.
fn live(site: &Site) -> Vec<String> {
    rule_change::live_shifts(site)
        .iter()
        .map(|shift| {
            let armed = shift.path("armed").and_then(fs::written_at).unwrap_or(0);
            format!("{} {armed}", shift.selected_shift().unwrap_or_default())
        })
        .collect()
}

/// Work on the records of `name`'s conversation while no other process does, and keep what `work`
/// leaves when it says something changed.
fn with_conversation<T>(
    site: &Site,
    name: &str,
    work: impl FnOnce(&mut Conversation) -> (T, bool),
) -> io::Result<T> {
    let dir = folder(site)?;
    let at = file(site, "conversation", name)?;
    let _held = PidLock::acquire(&dir.join("lock"), LOCK_TRIES)
        .ok_or_else(|| io::Error::other(format!("{} is held by another process", dir.display())))?;
    forget_old(&dir);
    let mut talk = read(&at).map_or_else(Conversation::default, |v| Conversation::from_json(&v));
    let (out, changed) = work(&mut talk);
    if changed {
        write::replace_private(&at, &talk.to_json().to_string())?;
    }
    Ok(out)
}

/// Keep a message the person wrote in `conversation`, as [`Conversation::hear`] takes it. `repeats`
/// says the host hands over the last message again at every step, `record` is how far the
/// conversation's record has got, and `written` gives all the agent wrote from a point on. With no
/// shift armed, only what the message that starts a shift asks for is kept.
///
/// # Errors
/// The records have no place for it, or it could not be written.
pub fn keep(
    site: &Site,
    conversation: &str,
    prompt: &str,
    repeats: bool,
    record: u64,
    written: impl FnOnce(Since) -> Option<String>,
) -> io::Result<()> {
    let Some(words) = domain::words_of(prompt).filter(|_| !conversation.is_empty()) else {
        return Ok(());
    };
    let starts = domain::after_start(prompt).is_some_and(|asked| !asked.is_empty());
    if !site.is_live() && !starts {
        return match file(site, "conversation", conversation) {
            Ok(at) if at.holds_file() => write::drop_path(&at),
            _ => Ok(()),
        };
    }
    let live = live(site);
    with_conversation(site, conversation, |talk| {
        let now = Since {
            at: clock::epoch_now(),
            record,
        };
        ((), talk.hear(now, words, repeats, &live, written))
    })
}

/// Remove the messages, passes and waiting changes nothing can use any more.
fn forget_old(dir: &Path) {
    let old = |p: &Path| {
        fs::metadata(p)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|at| crate::system::clock::age(at).ok())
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

/// Keep the message the prompt hook `hook` was handed, unless no person wrote it: the hook of a
/// worker, one the host did not start, one of a conversation started to answer one request and
/// exit, or of an agent another agent started. The app keeps the messages of its own conversations.
///
/// # Errors
/// As [`keep`].
pub fn hear(
    site: &Site,
    host: &str,
    hook: &str,
    (session, transcript): (&str, &str),
    prompt: &str,
) -> io::Result<()> {
    if unattended() || set(CHAT_ENV) || prompt.trim_start().starts_with(WATCHMAN) {
        return Ok(());
    }
    let above = parents();
    if !started_by_the_host(&above, host, hook) {
        if site.is_live() && owner_words::may_matter(prompt) {
            eprintln!("nightshift: the {hook} hook was not started by {host}, so what it was given is not taken for the owner's message");
        }
        return Ok(());
    }
    if started_without_a_person(&above, host) {
        if site.is_live() && !session.is_empty() {
            return with_conversation(site, session, |talk| {
                let first = !talk.nobody;
                talk.nobody = true;
                ((), first)
            });
        }
        return Ok(());
    }
    let repeats = hosts::field(host, "PROMPT_REPEATS").as_deref() == Some("1");
    let record = Path::new(transcript);
    keep(
        site,
        session,
        prompt,
        repeats,
        fs::length(record),
        |since| agent_wrote(record, since),
    )
}

/// Whether this hook call is a person's own message, as [`hear`] takes it.
#[must_use]
pub fn person_prompt(host: &str, hook: &str, prompt: &str) -> bool {
    if unattended() || set(CHAT_ENV) || prompt.trim_start().starts_with(WATCHMAN) {
        return false;
    }
    let above = parents();
    started_by_the_host(&above, host, hook) && !started_without_a_person(&above, host)
}

/// Whether the host's record holds `heard` as the person's own line; `None` when it cannot say.
#[must_use]
pub fn person_line(transcript: &Path, heard: &Heard) -> Option<bool> {
    limits::tail(transcript, RECORD_TAIL).and_then(|record| in_record(&record, heard))
}

/// All the conversation's own agent wrote from `since` on; `None` when that cannot be read.
#[must_use]
pub fn agent_wrote_since(transcript: &Path, since: Since) -> Option<String> {
    agent_wrote(transcript, since)
}

/// What a call needs and does not have.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Missing {
    /// The call comes from an agent no person talks to.
    Person,
    /// The owner's answer to this question.
    Answer(String),
    /// The host's own record of the conversation does not hold the message.
    Record,
    /// The guard did not see the call.
    Guard,
}

/// The conversation's agent that makes a call, as the host's payload names it.
#[derive(Debug, Clone, Copy)]
pub struct Caller<'a> {
    pub session: &'a str,
    /// The id the host gives an agent the conversation's own agent started, empty for that one.
    pub agent: &'a str,
    /// The host's record of the conversation, empty when it keeps none.
    pub transcript: &'a str,
    /// The shift this conversation works, when it works one.
    pub shift: Option<&'a str>,
}

/// What a message written at `written` may leave out of `change`.
fn place(site: &Site, change: &Change, own: Option<&str>, written: i64) -> Place {
    let only = || {
        let live = rule_change::live_shifts(site);
        let mut names = live.iter().map(Site::selected_shift);
        names.all(|n| n.as_deref() == change.shift())
    };
    Place {
        expected: own.map_or_else(only, |own| Some(own) == change.shift()),
        until: match change {
            Change::Extend {
                later: Later::Until { at, .. },
                ..
            } => clock::moment_after(written, *at),
            _ => None,
        },
    }
}

/// Give the change `asked` a pass when the latest message of the owner's in the caller's
/// conversation allows it; else let it wait there for their yes.
///
/// # Errors
/// What is missing, or the records that could not be read or written.
pub fn pass(site: &Site, caller: Caller, asked: &Proposal) -> io::Result<Result<(), Missing>> {
    if unattended() || !caller.agent.is_empty() {
        return Ok(Err(Missing::Person));
    }
    let name = conversation(caller.session);
    // The app keeps the record of its own conversations, and says itself how far it has got.
    let transcript = Path::new(if set(CHAT_ENV) { "" } else { caller.transcript });
    let now = Since {
        at: clock::epoch_now(),
        record: fs::length(transcript),
    };
    let live = live(site);
    with_conversation(site, &name, |talk| {
        if talk.nobody {
            return (Ok(Err(Missing::Person)), false);
        }
        let heard = talk.heard.clone();
        // The same command again, before its first pass was used.
        if heard
            .as_ref()
            .is_some_and(|h| pass_stands(site, asked, &name, h))
        {
            return (Ok(Ok(())), false);
        }
        let written = heard.as_ref().map_or(now.at, |h| h.at);
        let place = place(site, &asked.change, caller.shift, written);
        let mut after = talk.clone();
        let said = match after.ask(now, asked, &place, &live) {
            Ok(said) => said,
            Err(question) => {
                *talk = after;
                return (Ok(Err(Missing::Answer(question))), true);
            }
        };
        let record = limits::tail(transcript, RECORD_TAIL);
        let held = record
            .zip(heard.as_ref())
            .and_then(|(r, h)| in_record(&r, h));
        if held == Some(false) {
            return (Ok(Err(Missing::Record)), false);
        }
        *talk = after;
        let pass = json!({
            "until": now.at + PASS_FOR,
            "said": format!("{said}, in conversation {name}"),
            "conversation": name,
            "message": heard.as_ref().map(mark),
        });
        (leave(site, &asked.change, &pass).map(Ok), true)
    })?
}

/// Give `change` a pass for the person's own click in the app; `said` is what they clicked.
///
/// # Errors
/// The pass could not be written.
pub fn clicked(site: &Site, change: &Change, said: &str) -> io::Result<()> {
    let pass = json!({ "until": clock::epoch_now() + PASS_FOR, "said": said });
    leave(site, change, &pass)
}

fn pass_file(site: &Site, change: &Change) -> io::Result<PathBuf> {
    file(site, "pass", &change.key())
}

fn leave(site: &Site, change: &Change, pass: &Value) -> io::Result<()> {
    let at = pass_file(site, change)?;
    fs::create_dir_all(folder(site)?)?;
    write::replace_private(&at, &pass.to_string())
}

/// What tells `heard` from every other message of its conversation.
fn mark(heard: &Heard) -> Value {
    json!([heard.at, heard.text])
}

/// Whether the latest message of `conversation`, which is `heard`, left a pass not used yet.
fn pass_stands(site: &Site, asked: &Proposal, conversation: &str, heard: &Heard) -> bool {
    pass_file(site, &asked.change)
        .ok()
        .and_then(|at| read(&at))
        .is_some_and(|p| {
            p.get("conversation").and_then(Value::as_str) == Some(conversation)
                && p.get("message") == Some(&mark(heard))
                && p.get("until").and_then(Value::as_i64) >= Some(clock::epoch_now())
        })
}

/// Whether the message that gave `pass` is still the latest of its conversation. A click has none.
fn still_latest(site: &Site, pass: &Value) -> bool {
    let Some(name) = pass.get("conversation").and_then(Value::as_str) else {
        return true;
    };
    let heard = file(site, "conversation", name)
        .ok()
        .and_then(|at| read(&at))
        .and_then(|v| Conversation::from_json(&v).heard);
    heard.is_some_and(|h| pass.get("message") == Some(&mark(&h)))
}

/// Use up the pass left for `change`, once: of two commands that race for it, one gets it.
fn take(site: &Site, change: &Change) -> io::Result<Option<Request>> {
    let at = pass_file(site, change)?;
    let mine = at.with_extension(format!("taken.{}", crate::system::env::process_id()));
    match fs::rename(&at, &mine) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        moved => moved?,
    }
    let pass = read(&mine);
    write::drop_path(&mine)?;
    Ok(pass.filter(|p| still_latest(site, p)).and_then(|p| {
        let until = p.get("until")?.as_i64()?;
        let said = p.get("said")?.as_str()?.to_owned();
        (clock::epoch_now() <= until).then_some(Request {
            said,
            pass: Some(p),
        })
    }))
}

/// The owner's request for `asked`, from its pass or from the person's own terminal.
///
/// # Errors
/// Why the change is refused, and how the owner asks for it.
pub fn proven(site: &Site, asked: &Proposal, call: &[String]) -> Result<Request, String> {
    if asked.settled {
        return Ok(Request {
            said: "asked for before".to_owned(),
            pass: None,
        });
    }
    if unattended() {
        return Err(refusal(&Missing::Person, call, &asked.change));
    }
    if let Some(request) =
        take(site, &asked.change).map_err(|e| format!("the request cannot be read: {e}"))?
    {
        return Ok(request);
    }
    if typed_by_a_person() {
        return Ok(Request {
            said: "the owner typed it in a terminal".to_owned(),
            pass: None,
        });
    }
    Err(refusal(&Missing::Guard, call, &asked.change))
}

/// Give the request back after the change it allowed was not made, so the same command can run
/// again. A click is spent whatever came of it.
pub fn give_back(site: &Site, asked: &Proposal, request: &Request) {
    let pass = request
        .pass
        .as_ref()
        .filter(|p| p.get("conversation").is_some());
    if let Some(pass) = pass {
        if let Err(e) = leave(site, &asked.change, pass) {
            eprintln!("nightshift: the owner's request was not kept for another try: {e}");
        }
    }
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

/// `call` as the owner runs it in a terminal of their own, which holds no variable of this
/// conversation: with the shift that `change` is for, unless it names one.
fn in_own_terminal(call: &[String], change: &Change) -> String {
    let mut call = call.to_vec();
    let named = |w: &String| w == "--shift" || w.starts_with("--shift=");
    if let Some(shift) = change.shift().filter(|_| !call.iter().any(named)) {
        call.extend(["--shift".to_owned(), shift.to_owned()]);
    }
    spelled(&call)
}

/// Why `call`, which asks for `change`, is refused, and how the owner asks for it.
#[must_use]
pub fn refusal(missing: &Missing, call: &[String], change: &Change) -> String {
    let elsewhere = format!(
        "changes it in the app, or runs this in a terminal of their own: {}",
        in_own_terminal(call, change)
    );
    let only = "only the owner's own request changes an armed shift's rules or deadline";
    match missing {
        Missing::Person => format!(
            "{only}, and no person answers this agent. Nothing was changed. The owner asks for it in a conversation of the project, {elsewhere}"
        ),
        Missing::Answer(question) => format!(
            "{only}, and their latest message is not exactly this one and nothing else, so it waits for their answer. Nothing was changed. Write them this question exactly as it stands, as the last thing you write: {question} Until they answer, work on without writing to them, or end what you write with it again: their yes counts only when it was the last thing asked. After a plain yes run the same command again; a no drops the change; after any other message put the question again. A message that is nothing but the change, such as \"allow sudo for this shift\" or \"extend by 2 hours\", is enough by itself. The owner also {elsewhere}"
        ),
        Missing::Record => format!(
            "{only}, and the host's own record of this conversation does not hold the message that asks for it. Nothing was changed. The owner writes it here again, {elsewhere}"
        ),
        Missing::Guard => format!(
            "{only}, and this call was not seen in a conversation with them. Nothing was changed. An agent runs the command on its own with the host's shell tool, where Nightshift's hooks read it. The owner {elsewhere}"
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::who_typed::{agents, cut_loose, interactive, one_request, started_by_an_agent};
    use super::*;
    use crate::system::process::Row;

    fn row(pid: u32, name: &str) -> Row {
        Row {
            pid,
            parent: pid + 1,
            group: None,
            cpu: None,
            memory: None,
            age: None,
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
    fn an_editor_that_shares_its_name_with_an_agent_is_not_taken_for_one() {
        let chain = [row(1, "claude"), row(2, "zsh"), row(3, "cursor")];
        assert!(!agents().contains(&"cursor".to_owned()));
        assert!(!started_by_an_agent(&chain, &agents()));
        assert!(!started_without_a_person(&chain, "claude"));
    }

    #[test]
    fn a_program_let_go_by_what_started_it_is_no_persons_terminal() {
        let chain = |names: &[&str]| -> Vec<Row> {
            let count = u32::try_from(names.len()).expect("few");
            let pids = (0..count).map(|i| count - i);
            names
                .iter()
                .zip(pids)
                .map(|(n, pid)| Row {
                    pid,
                    parent: pid - 1,
                    group: None,
                    cpu: None,
                    memory: None,
                    age: None,
                    name: (*n).to_owned(),
                })
                .collect()
        };
        for person in [
            &["-zsh", "login", "Terminal", "launchd"][..],
            &["zsh", "tmux", "systemd"],
            &["bash", "sshd", "sshd", "systemd"],
            &["bash"],
        ] {
            assert!(!cut_loose(&chain(person)), "{person:?}");
        }
        for loose in [
            &["zsh", "script", "launchd"][..],
            &["python3", "launchd"],
            &["bash", "launchd"],
            &["launchd"],
        ] {
            assert!(cut_loose(&chain(loose)), "{loose:?}");
        }
    }

    #[test]
    fn a_shell_given_a_command_or_a_script_is_no_persons() {
        for line in [
            "-zsh",
            "/bin/zsh -il",
            "bash --init-file /x/integration.sh -i",
            "pwsh -noexit -command x",
        ] {
            assert!(interactive(line), "{line}");
        }
        for line in [
            "zsh -c ns extend --hours 2",
            "bash -lc x",
            "sh /tmp/x.sh",
            "cmd /c x",
        ] {
            assert!(!interactive(line), "{line}");
        }
    }

    /// A line of a Claude conversation's record.
    fn line(kind: &str, time: &str, text: &str) -> String {
        let message = json!({ "role": kind, "content": [{ "type": "text", "text": text }] });
        let time = format!("2026-12-20T{time}Z");
        json!({ "type": kind, "timestamp": time, "message": message }).to_string() + "\n"
    }

    fn heard(at: i64, texts: &[&str]) -> Heard {
        let mut talk = Conversation::default();
        for (text, before) in texts
            .iter()
            .rev()
            .zip((0..).step_by(60))
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
        {
            let now = Since {
                at: at - before,
                record: 0,
            };
            talk.hear(now, text, false, &[], |_| None);
        }
        talk.heard.expect("heard")
    }

    #[test]
    fn a_message_counts_only_when_the_hosts_record_holds_it_as_the_persons_line() {
        let at = clock::parse_moment("2026-12-20T10:00:00Z").expect("a time");
        let one = heard(at, &["allow daemons"]);
        let agent = line("assistant", "10:00:05", "allow daemons");
        let holds = |record: String| in_record(&(record + &agent), &one);
        let person = |time: &str, text: &str| line("user", time, text);
        assert_eq!(holds(person("10:00:00", "allow daemons")), Some(true));
        let command = "<command-name>/x</command-name><command-args>allow daemons</command-args>";
        assert_eq!(holds(person("10:00:00", command)), Some(true));
        for other in [
            person("10:00:00", "run the tests"),
            person("10:00:00", "should we allow daemons?"),
            person("05:00:00", "allow daemons"),
            person("09:59:00", "run the tests")
                + &person("10:00:00", "<task-notification>allow daemons"),
        ] {
            assert_eq!(holds(other.clone()), Some(false), "{other}");
        }
        // A record that holds no line of a person's says nothing.
        assert_eq!(holds(String::new()), None);

        // The same words a minute later are a message of their own, with a line of its own.
        let again = heard(at, &["allow daemons", "allow daemons"]);
        let first = person("09:59:00", "allow daemons");
        assert_eq!(in_record(&first, &again), Some(false));
        let second = first + &person("10:00:00", "allow daemons");
        assert_eq!(in_record(&second, &again), Some(true));
    }

    #[test]
    fn a_record_without_times_is_read_from_its_last_line_of_the_persons() {
        let one = heard(1_000, &["allow daemons"]);
        let line = |role: &str, text: &str| {
            json!({ "role": role, "message": { "content": [{ "type": "text", "text": text }] } })
                .to_string()
                + "\n"
        };
        let typed = |text: &str| {
            line(
                "user",
                &format!("<timestamp>now</timestamp>\n<user_query>\n{text}\n</user_query>"),
            )
        };
        let after = line("assistant", "Done.");
        assert_eq!(
            in_record(&(typed("allow daemons") + &after), &one),
            Some(true)
        );
        let older = typed("allow daemons") + &typed("run the tests") + &after;
        assert_eq!(in_record(&older, &one), Some(false));
    }

    #[test]
    fn a_command_is_spelled_so_a_shell_reads_it_back() {
        let call = ["set-rule", "forbiddenCommands", "git push|it's"].map(str::to_owned);
        assert_eq!(
            spelled(&call),
            r"ns set-rule forbiddenCommands 'git push|it'\''s'"
        );
        let change = Change::Extend {
            later: domain::Later::Hours(2),
            shift: "garden".into(),
        };
        let call = ["extend", "--hours", "2"].map(str::to_owned);
        assert_eq!(
            in_own_terminal(&call, &change),
            "ns extend --hours 2 --shift garden"
        );
    }
}
