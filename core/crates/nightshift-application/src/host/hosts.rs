//! The hosts Nightshift runs under, from the descriptors the plugin ships in `hosts/<host>.conf`,
//! compiled in. A descriptor's data fields are read as text, never run.

use crate::system::process::{Command, Run as _, Stdio};
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, RwLock};
use std::time::Duration;

use crate::system::process::{self, Alive};

use nightshift_domain::agent_identity::Model;
use nightshift_domain::shared_text;
use nightshift_domain::worker_choice::{EffortSpelling, Spelling};

use crate::host::host_adapter::HostAdapter;

/// One registered host: its name, its descriptor's text, and the adapter that holds its behaviour.
struct Entry {
    name: &'static str,
    descriptor: &'static str,
    adapter: &'static (dyn HostAdapter + Sync),
}

/// What a host registers: the text of its descriptor and its adapter.
#[derive(Clone, Copy)]
pub struct Registration {
    pub descriptor: &'static str,
    pub adapter: &'static (dyn HostAdapter + Sync),
}

/// Every registered host, in name order. The hosts the plugin ships are registered when the
/// registry is first read; [`register`] adds another.
static REGISTRY: LazyLock<RwLock<Vec<Entry>>> = LazyLock::new(|| {
    let mut entries = Vec::new();
    for registration in crate::host::host_adapter::shipped() {
        if let Err(e) = add(&mut entries, registration) {
            eprintln!("ns: a shipped host was not registered: {e}");
        }
    }
    RwLock::new(entries)
});

fn entries() -> std::sync::RwLockReadGuard<'static, Vec<Entry>> {
    REGISTRY
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// The first assignment of `key=` in a descriptor: single-quoted or one plain word.
fn assigned(source: &str, key: &str) -> Option<String> {
    for line in source.lines() {
        let line = nightshift_domain::line_ends::bare(line);
        let Some(value) = line.strip_prefix(key) else {
            continue;
        };
        if let Some(quoted) = value.strip_prefix('\'').and_then(|v| v.strip_suffix('\'')) {
            return Some(quoted.to_owned());
        }
        if value.contains('\'') || value.contains(char::is_whitespace) {
            return Some(String::new());
        }
        return Some(value.to_owned());
    }
    None
}

fn add(entries: &mut Vec<Entry>, registration: Registration) -> Result<(), String> {
    let name = assigned(registration.descriptor, "NS_HOST=").unwrap_or_default();
    let plain = !name.is_empty()
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
    if !plain {
        return Err(format!(
            "a host descriptor needs NS_HOST=<name> in lower-case letters, digits and hyphens, and this one names `{name}`"
        ));
    }
    if entries.iter().any(|e| e.name == name) {
        return Err(format!("the host {name} is already registered"));
    }
    entries.push(Entry {
        name: Box::leak(name.into_boxed_str()),
        descriptor: registration.descriptor,
        adapter: registration.adapter,
    });
    entries.sort_by_key(|e| e.name);
    Ok(())
}

/// Register another host beside the shipped ones. Everything that lists hosts or asks one for a
/// capability reads the registry, so the host needs nothing else.
///
/// # Errors
/// The descriptor names no host, or the host is registered already.
pub fn register(registration: Registration) -> Result<(), String> {
    let mut entries = REGISTRY
        .write()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    add(&mut entries, registration)
}

/// Every registered host, in name order.
#[must_use]
pub fn names() -> Vec<&'static str> {
    entries().iter().map(|e| e.name).collect()
}

/// Whether `name` is a registered host.
#[must_use]
pub fn known(name: &str) -> bool {
    entries().iter().any(|e| e.name == name)
}

/// That no registered host is named `said`, and the hosts there are.
#[must_use]
pub fn no_host(said: &str) -> String {
    nightshift_domain::fits::AGENT.refusal(said, names())
}

/// The adapter `host` registered.
#[must_use]
pub fn adapter(host: &str) -> Option<&'static (dyn HostAdapter + Sync)> {
    entries().iter().find(|e| e.name == host).map(|e| e.adapter)
}

/// A descriptor's `NS_HOST_<FIELD>` value: the first assignment, single-quoted or one plain word;
/// empty when the descriptor does not set it; `None` for a host that is not registered.
#[must_use]
pub fn field(host: &str, name: &str) -> Option<String> {
    let source = entries().iter().find(|e| e.name == host)?.descriptor;
    Some(assigned(source, &format!("NS_HOST_{name}=")).unwrap_or_default())
}

/// The flag that has `host`'s CLI trust the folder it runs in, when `said` is it refusing one the
/// person has not trusted yet.
#[must_use]
pub fn trust_asked(host: &str, said: &str) -> Option<String> {
    let set = |name| field(host, name).filter(|value| !value.is_empty());
    said.contains(&set("UNTRUSTED_WORDS")?)
        .then(|| set("TRUST_FLAG"))
        .flatten()
}

/// The ways a person opens one of `host`'s conversations, as its descriptor spells them.
fn openers(host: &str) -> Vec<String> {
    field(host, "OPEN_CONVERSATION")
        .unwrap_or_default()
        .split(" ; ")
        .map(str::trim)
        .filter(|way| !way.is_empty())
        .map(str::to_owned)
        .collect()
}

/// How a person opens the conversation `id` of `host` that works in `workspace`: the command of the
/// host's CLI, then each link; none without an id, or for a host that names no way.
#[must_use]
pub fn open_conversation(host: &str, id: &str, workspace: &Path) -> Vec<String> {
    if id.is_empty() {
        return Vec::new();
    }
    let workspace = workspace.display().to_string();
    openers(host)
        .into_iter()
        .map(|way| {
            way.replace(shared_text::ID, id)
                .replace(shared_text::WORKSPACE, &workspace)
        })
        .collect()
}

/// The command that opens the conversation `id` of `host` in a terminal; empty when there is none.
#[must_use]
pub fn resume_command(host: &str, id: &str, workspace: &Path) -> String {
    open_conversation(host, id, workspace)
        .into_iter()
        .next()
        .unwrap_or_default()
}

/// What each registered host's text about its own conversations looks like.
#[must_use]
pub fn conversation_words() -> Vec<shared_text::Host> {
    names()
        .into_iter()
        .map(|name| shared_text::Host {
            name: name.to_owned(),
            folder: field(name, "PLUGIN_DIR")
                .unwrap_or_default()
                .split('/')
                .next()
                .unwrap_or_default()
                .to_owned(),
            openers: openers(name),
        })
        .collect()
}

/// The host that keeps the transcript at `transcript` in its folder of the person's home; empty when
/// none registered does.
#[must_use]
pub fn keeping(transcript: &Path) -> String {
    let path = crate::project::paths::shown(transcript);
    conversation_words()
        .into_iter()
        .find(|h| !h.folder.is_empty() && path.contains(&format!("/{}/", h.folder)))
        .map_or_default(|h| h.name)
}

/// The host whose sandbox holds this command, by the variables it sets there; `None` outside one.
#[must_use]
pub fn sandbox() -> Option<&'static str> {
    let set = |name: &str| crate::system::env::var_os(name).is_some_and(|value| !value.is_empty());
    names()
        .into_iter()
        .find(|host| field(host, "SANDBOX_ENV").is_some_and(|all| all.split_whitespace().any(set)))
}

/// Whether the sandbox this command runs in hides if the process recorded as `pid` still lives.
#[must_use]
pub fn hidden(pid: &str, start: &str) -> bool {
    sandbox().is_some()
        && match process::recorded(pid, start) {
            Alive::Unknown => true,
            Alive::No => process::sandbox_has_own_pids(),
            Alive::Yes | Alive::Invalid => false,
        }
}

/// Whether the process `pid` runs, or may run where this command cannot see it.
#[must_use]
pub fn may_run(pid: &str) -> bool {
    matches!(process::pid_alive(pid), Alive::Yes | Alive::Unknown) || hidden(pid, "")
}

/// The process of `host` that this one was started by, under any name its CLI has; `None` when none
/// is near or the system cannot say.
#[must_use]
pub fn process_above(host: &str) -> Option<String> {
    let known = ["BIN", "BIN_ALIASES"]
        .map(|name| field(host, name).unwrap_or_default())
        .join(" ");
    let names: Vec<&str> = std::iter::once(host)
        .chain(known.split_whitespace())
        .collect();
    crate::system::process::ancestor_named(&names, crate::system::env::process_id())
}

/// What a person types in `host` to call the Nightshift skill `name`.
#[must_use]
pub fn typed_skill(host: &str, name: &str) -> String {
    let prefix = field(host, "SKILL_PREFIX").unwrap_or_default();
    format!("{prefix}{name}")
}

/// Whether the descriptor's `NS_HOST_<FIELD>` list, words separated by spaces, holds `word`.
#[must_use]
pub fn listed(host: &str, name: &str, word: &str) -> bool {
    field(host, name)
        .unwrap_or_default()
        .split_whitespace()
        .any(|w| w == word)
}

/// The host a record written before hosts were named belongs to: the one whose descriptor says
/// so, else the first registered.
#[must_use]
pub fn legacy_default() -> &'static str {
    let all = names();
    all.iter()
        .find(|h| field(h, "LEGACY_DEFAULT").as_deref() == Some("1"))
        .or(all.first())
        .copied()
        .unwrap_or_default()
}

/// The conversation a registered host's environment names: the first set variable among the
/// hosts' `SESSION_ENV`; empty when none is.
#[must_use]
pub fn bound_session() -> String {
    names()
        .into_iter()
        .flat_map(|h| {
            field(h, "SESSION_ENV")
                .unwrap_or_default()
                .split_whitespace()
                .map(str::to_owned)
                .collect::<Vec<_>>()
        })
        .find_map(|name| crate::system::env::var(name).ok().filter(|v| !v.is_empty()))
        .unwrap_or_default()
}

/// The host a scheduled entry starts when the owner names no agent: the configured schedule
/// default when that host has a scheduled entry, else the first installed host that has one, else
/// the first registered host that has one.
#[must_use]
pub fn schedule_host() -> Option<&'static str> {
    let has_entry = |host: &str| field(host, "SCHEDULE_AGENT").is_some_and(|a| !a.is_empty());
    let configured = crate::crew::agents_config::read_or_empty()
        .schedule_default
        .map(|seat| seat.host);
    if let Some(host) = &configured {
        if let Some(found) = names().into_iter().find(|h| h == host && has_entry(h)) {
            return Some(found);
        }
        eprintln!(
            "ns: the configured schedule default {host} has no scheduled entry of its own; the entry uses an installed host that has one, or name another with --agent"
        );
    }
    let with_entry: Vec<&'static str> = names().into_iter().filter(|h| has_entry(h)).collect();
    with_entry
        .iter()
        .find(|h| found(h).path.is_some())
        .or(with_entry.first())
        .copied()
}

/// The headless command `host`'s scheduled entry runs: with `full` access its
/// `SCHEDULE_AGENT_FULL` when it has one, else its `SCHEDULE_AGENT`, the access it ships with.
#[must_use]
pub fn schedule_agent(host: &str, full: bool) -> String {
    let full_agent = full
        .then(|| field(host, "SCHEDULE_AGENT_FULL"))
        .flatten()
        .filter(|a| !a.is_empty());
    full_agent
        .or_else(|| field(host, "SCHEDULE_AGENT"))
        .unwrap_or_default()
}

/// Whether `host`'s scheduled entry runs with less than full access unless full is chosen: it has
/// a `SCHEDULE_AGENT_FULL` apart from its `SCHEDULE_AGENT`.
#[must_use]
pub fn schedule_access_narrowed(host: &str) -> bool {
    field(host, "SCHEDULE_AGENT_FULL").is_some_and(|a| !a.is_empty())
}

/// The variables that name a project under any registered host, each once, in host order: the
/// bindings a conversation carries, which a command aimed at another project must not inherit.
#[must_use]
pub fn project_bindings() -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for host in names() {
        for name in field(host, "PROJECT_ENV")
            .unwrap_or_default()
            .split_whitespace()
        {
            if !out.iter().any(|n| n == name) {
                out.push(name.to_owned());
            }
        }
    }
    out
}

/// What ties a command to the conversation it runs in, under any registered host: the variables
/// that name its project and its session, those the host sets in what its agent runs, and
/// Nightshift's own for its workspace and shift. An agent the app starts for another conversation is
/// started without them, so its commands never read as another host's.
#[must_use]
pub fn conversation_bindings() -> Vec<String> {
    let mut out = project_bindings();
    out.extend(conversation_marks());
    out.extend(["NIGHTSHIFT_WORKSPACE", "NIGHTSHIFT_SHIFT"].map(str::to_owned));
    out
}

/// The variables by which any registered host tells a command whose conversation runs it. An agent
/// of a shift is started without those of the conversation that starts it, whose work it would
/// otherwise be taken for.
#[must_use]
pub fn conversation_marks() -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for host in names() {
        let named = ["SESSION_ENV", "AGENT_SHELL_ENV"]
            .map(|key| field(host, key).unwrap_or_default())
            .join(" ");
        for name in named.split_whitespace() {
            if !out.iter().any(|n| n == name) {
                out.push(name.to_owned());
            }
        }
    }
    out
}

/// The project a registered host's environment names: the first of [`project_bindings`] that is set.
#[must_use]
pub fn bound_project() -> Option<PathBuf> {
    project_bindings()
        .iter()
        .find_map(|name| crate::system::env::var_os(name).filter(|v| !v.is_empty()))
        .map(PathBuf::from)
}

/// How `host`'s CLI spells a model and an effort on its command line, from its descriptor.
#[must_use]
pub fn spelling(host: &str) -> Spelling {
    let get = |name| field(host, name).unwrap_or_default();
    let or = |value: String, default: &str| {
        if value.is_empty() {
            default.to_owned()
        } else {
            value
        }
    };
    let effort = get("EFFORT_FLAG");
    Spelling {
        host: host.to_owned(),
        model_flag: or(get("MODEL_FLAG"), "--model"),
        effort: if get("EFFORT_IN_MODEL") == "1" {
            EffortSpelling::InModel
        } else if let Some((flag, prefix)) = effort.split_once(' ') {
            EffortSpelling::Config {
                flag: flag.to_owned(),
                prefix: prefix.to_owned(),
            }
        } else {
            EffortSpelling::Flag(or(effort, "--effort"))
        },
    }
}

/// How long a host's program has to answer a question about itself.
const ANSWER_TIME: Duration = Duration::from_secs(30);

/// What a host's `program` prints when it is asked `args`, and its exit code: `None` when it cannot
/// be started or has not ended in time, as on a lost connection.
#[must_use]
pub fn answer(program: &str, args: &[&str]) -> (String, Option<i32>) {
    let mut asked = Command::new(process::invocable(program));
    asked.args(args);
    captured(asked, program, false, ANSWER_TIME)
}

/// How long a probe may run before it is ended, so a CLI waiting on the network cannot hold the
/// list: `NS_HOSTS_PROBE_SECONDS`, 10 by default.
fn probe_limit() -> Duration {
    let seconds = crate::system::env::var("NS_HOSTS_PROBE_SECONDS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(10);
    Duration::from_secs(seconds)
}

/// What a probe prints, with no prompt and stdin closed; its errors too, interleaved as written,
/// when `merge` is set.
#[must_use]
pub fn probe(bin: &str, args: &str, merge: bool) -> String {
    probe_with(bin, args, merge, &[])
}

/// [`probe`] with `env` added to the CLI's environment: a connection's own settings and key.
#[must_use]
pub fn probe_with(bin: &str, args: &str, merge: bool, env: &[(String, String)]) -> String {
    let mut command = Command::new(process::invocable(bin));
    command
        .args(args.split_whitespace())
        .envs(env.iter().map(|(k, v)| (k, v)));
    captured(command, bin, merge, probe_limit()).0
}

/// The options that keep one request to the CLI of `host` to reading; none for a CLI without them.
#[must_use]
pub fn reading_options(host: &str) -> Vec<String> {
    options(host, "ASK_READ_ARGS")
}

/// The options the field `key` of `host` holds, split on blanks.
#[must_use]
pub fn options(host: &str, key: &str) -> Vec<String> {
    let words = field(host, key).unwrap_or_default();
    words.split_whitespace().map(str::to_owned).collect()
}

/// What `command` prints and its exit code, `None` when it did not start, was ended by a signal or
/// was still running at `limit` and was ended then. Its input is closed.
#[must_use]
pub fn captured(
    command: Command,
    name: &str,
    merge: bool,
    limit: Duration,
) -> (String, Option<i32>) {
    captured_until(command, name, merge, limit, |_| false)
}

/// The first line `command` prints within `limit`, `None` when it prints none. The command is
/// ended once it has answered: a CLI can print its answer and stay at work.
#[must_use]
pub fn first_line(command: Command, name: &str, limit: Duration) -> Option<String> {
    let line = |text: &[u8]| {
        String::from_utf8_lossy(text)
            .split_inclusive('\n')
            .filter(|l| l.ends_with('\n'))
            .map(str::trim)
            .find(|l| !l.is_empty())
            .map(str::to_owned)
    };
    let (text, _) = captured_until(command, name, false, limit, |text| line(text).is_some());
    // A command that has ended may leave its last line open.
    line(format!("{text}\n").as_bytes())
}

/// [`captured`], ended before `limit` once what was printed is `enough`.
fn captured_until(
    mut command: Command,
    name: &str,
    merge: bool,
    limit: Duration,
    enough: impl Fn(&[u8]) -> bool,
) -> (String, Option<i32>) {
    let file = crate::system::env::temp_dir().join(format!(
        "ns-hosts-{}-{}",
        crate::system::env::process_id(),
        PROBES.fetch_add(1, std::sync::atomic::Ordering::SeqCst)
    ));
    let Ok(out) = crate::system::fs::File::create(&file) else {
        return (String::new(), None);
    };
    let err = if merge {
        out.try_clone().map_or_else(|_| Stdio::null(), Stdio::from)
    } else {
        Stdio::null()
    };
    command
        .stdin(Stdio::null())
        .stdout(Stdio::from(out))
        .stderr(err);
    let exit = command.spawn().ok().and_then(|mut child| {
        await_probe(&mut child, name, limit, || {
            enough(&probe_output(&file, name))
        })
    });
    let text = probe_output(&file, name);
    if let Err(e) = crate::system::write::drop_path(&file) {
        eprintln!(
            "ns: the probe output {} was not removed: {e}",
            file.display()
        );
    }
    (String::from_utf8_lossy(&text).into_owned(), exit)
}

/// A probe waited for until it exits, or ended once its time is up or it `answered`: its exit code.
fn await_probe(
    child: &mut crate::system::process::Child,
    bin: &str,
    limit: Duration,
    answered: impl Fn() -> bool,
) -> Option<i32> {
    let started = crate::system::clock::instant();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return status.code(),
            Ok(None) if crate::system::clock::since(started) < limit && !answered() => {
                crate::system::clock::sleep(Duration::from_millis(100));
            }
            _ => {
                end_probe(child, bin, Duration::ZERO);
                return None;
            }
        }
    }
}

/// A probe ended, with `closes` to exit by itself first; a failure to end it is told.
fn end_probe(child: &mut crate::system::process::Child, name: &str, closes: Duration) {
    if let Err(e) = crate::system::process::end_gently(child, closes) {
        eprintln!("ns: the probe {name} was not stopped: {e}");
    }
}

/// What the probe `bin` wrote to `file`; a read that failed is told.
fn probe_output(file: &Path, bin: &str) -> Vec<u8> {
    let mut text = Vec::new();
    if let Ok(mut f) = crate::system::fs::File::open(file) {
        if let Err(e) = f.read_to_end(&mut text) {
            eprintln!(
                "ns: the output of {bin} was not read from {}: {e}",
                file.display()
            );
        }
    }
    text
}

/// How long a CLI whose input has closed has to exit by itself.
const CLOSES_WITHIN: Duration = Duration::from_secs(10);

/// Start the CLI at `cli` with `args` and `env`, write `input` to it, and read what it prints a
/// line at a time until `done` takes a line or the probe's time is up; then close its input and
/// let it finish. For a CLI that answers a request on its input rather than an argument.
#[must_use]
pub fn exchange(
    cli: &Path,
    args: &[&str],
    env: &[(String, String)],
    input: &str,
    done: impl Fn(&str) -> bool,
) -> Vec<String> {
    let mut command = Command::new(cli);
    command
        .args(args)
        .envs(env.iter().map(|(k, v)| (k, v)))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let Ok(mut child) = command.spawn() else {
        return Vec::new();
    };
    let mut stdin = child.stdin.take();
    if let Some(pipe) = stdin.as_mut() {
        feed(pipe, input, cli);
    }
    let (tx, rx) = std::sync::mpsc::channel::<String>();
    if let Some(stdout) = child.stdout.take() {
        std::thread::spawn(move || forward_lines(stdout, &tx));
    }
    let (started, limit) = (crate::system::clock::instant(), probe_limit());
    let mut lines = Vec::new();
    while let Some(left) = limit.checked_sub(crate::system::clock::since(started)) {
        let Ok(line) = rx.recv_timeout(left) else {
            break;
        };
        let last = done(&line);
        lines.push(line);
        if last {
            break;
        }
    }
    drop(stdin);
    end_probe(&mut child, &cli.display().to_string(), CLOSES_WITHIN);
    lines
}

/// `input` written to a CLI's stdin. A CLI that exits before reading has closed the pipe; it then
/// prints nothing to read, so only another failure is told.
fn feed(pipe: &mut dyn std::io::Write, input: &str, cli: &Path) {
    if let Err(e) = pipe.write_all(input.as_bytes()).and_then(|()| pipe.flush()) {
        if e.kind() != std::io::ErrorKind::BrokenPipe {
            eprintln!("ns: writing to {} failed: {e}", cli.display());
        }
    }
}

/// Each line a CLI prints sent on `tx`, until it closes its output or nobody listens.
fn forward_lines(stdout: Box<dyn std::io::Read + Send>, tx: &std::sync::mpsc::Sender<String>) {
    use std::io::BufRead as _;
    for line in std::io::BufReader::new(stdout)
        .lines()
        .map_while(Result::ok)
    {
        if tx.send(line).is_err() {
            break;
        }
    }
}

static PROBES: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// The version a `--version` probe printed: the first word that starts with a digit on its first
/// line with text, else that whole line.
#[must_use]
pub fn version_token(text: &str) -> String {
    let line = text
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or_default();
    line.split_whitespace()
        .find(|w| w.starts_with(|c: char| c.is_ascii_digit()))
        .unwrap_or(line)
        .to_owned()
}

/// `yes`, `no` or `unknown`, from what a sign-in probe printed.
#[must_use]
pub fn signed_in(text: &str, probed: bool) -> &'static str {
    if !probed {
        return "unknown";
    }
    let text = text.replace('\r', "");
    let lower = text.to_lowercase();
    let logged_in = |value: &str| {
        text.match_indices("\"loggedIn\"").any(|(at, key)| {
            let rest = text[at + key.len()..].trim_start();
            rest.strip_prefix(':')
                .is_some_and(|r| r.trim_start().starts_with(value))
        })
    };
    if lower.contains("not logged in") || lower.contains("not signed in") || logged_in("false") {
        "no"
    } else if lower.contains("logged in") || logged_in("true") {
        "yes"
    } else {
        "unknown"
    }
}

/// The date a sign-in probe's JSON says the sign-in ends on.
fn sign_in_ends(text: &str) -> Option<String> {
    let (open, close) = (text.find('{')?, text.rfind('}')?);
    let said: serde_json::Value = serde_json::from_str(text.get(open..=close)?).ok()?;
    said["loginExpiresAt"].as_str().map(str::to_owned)
}

/// Whether `host`'s CLI is signed in, as its own probe says: `yes`, `no` or `unknown`. It starts no
/// session and spends nothing.
#[must_use]
pub fn sign_in_of(host: &str) -> &'static str {
    let args = field(host, "AUTH_ARGS").unwrap_or_default();
    if args.is_empty() {
        return "unknown";
    }
    match found(host).path {
        Some(path) => signed_in(&probe(&path.display().to_string(), &args, true), true),
        None => "unknown",
    }
}

/// What a person runs in a terminal to sign `host`'s CLI in: its sign-in command, or the CLI by
/// itself when that is what asks for the sign-in. `None` for a host with no CLI.
#[must_use]
pub fn sign_in_command(host: &str) -> Option<String> {
    let set = |name| field(host, name).filter(|v| !v.is_empty());
    let cli = found(host).path.map(|p| p.display().to_string())?;
    Some(match set("LOGIN_ARGS") {
        Some(arguments) => format!("{cli} {arguments}"),
        None => cli,
    })
}

/// A model or worker name Nightshift accepts: ASCII letters, digits and `._:+-` (brackets, `=`
/// and commas aside), not starting with `-`, at most 120 characters.
#[must_use]
pub fn worker_name_ok(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 120
        && !name.starts_with('-')
        && name
            .chars()
            .filter(|c| !matches!(c, '[' | ']' | '=' | ','))
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | ':' | '+' | '-'))
}

/// The mark a model list puts after the model it runs when none is named.
const DEFAULT_MARK: &str = "(default)";
/// The mark a model list puts after the model in use: state that goes stale, not the name.
const CURRENT_MARK: &str = "(current)";

/// The models a model-list probe printed, one per line as `<id>\t<label>` or `<id> - <label>`,
/// each once, the one the CLI marks `(default)` as the default, and the names without the marks.
#[must_use]
pub fn listed_models(text: &str) -> Vec<Model> {
    let mut out: Vec<Model> = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        let pair = line.split_once('\t').or_else(|| line.split_once(" - "));
        let Some((id, label)) = pair else { continue };
        if !worker_name_ok(id) || out.iter().any(|m| m.id == id) {
            continue;
        }
        let default = label.contains(DEFAULT_MARK);
        let label = label.replace(DEFAULT_MARK, "").replace(CURRENT_MARK, "");
        out.push(Model {
            label: Some(label.trim().to_owned()).filter(|l| !l.is_empty()),
            default,
            ..Model::discovered(id)
        });
    }
    out
}

/// What a host's model list says: its models, and the provider when the list names one.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Listing {
    pub models: Vec<Model>,
    pub provider: Option<String>,
}

/// What looking up `host`'s CLI found: the program to run, and what was passed over.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    /// The program to run; `None` when this host's CLI is not on the computer.
    pub path: Option<PathBuf>,
    /// A program of the expected name that is not this host's CLI.
    pub instead: Option<PathBuf>,
    /// Why the program used is not the expected one, or why none is this host's.
    pub warning: Option<String>,
}

/// The names `host`'s CLI is installed under: the descriptor's, then each alias.
fn cli_names(host: &str) -> Vec<String> {
    let mut names = Vec::new();
    if let Some(bin) = field(host, "BIN").filter(|b| !b.is_empty()) {
        names.push(bin);
    }
    names.extend(
        field(host, "BIN_ALIASES")
            .unwrap_or_default()
            .split_whitespace()
            .map(str::to_owned),
    );
    names
}

/// The file name of `path`, without a Windows extension.
fn stem(path: &Path) -> String {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let lower = name.to_ascii_lowercase();
    for ext in [".exe", ".cmd", ".bat", ".com"] {
        if let Some(stem) = lower.strip_suffix(ext) {
            return stem.to_owned();
        }
    }
    lower
}

/// Whether `path` is `host`'s own CLI. A host that names no words in `BIN_HELP` takes any program
/// of the expected name. Cursor's CLI says those words in `--help`, or its file is `cursor-agent`.
fn is_cli(host: &str, path: &Path) -> bool {
    let words = field(host, "BIN_HELP").unwrap_or_default();
    if words.is_empty() {
        return true;
    }
    let resolved = crate::system::fs::resolved_or_same(path);
    let aliases = field(host, "BIN_ALIASES").unwrap_or_default();
    if aliases
        .split_whitespace()
        .any(|alias| stem(&resolved) == alias || stem(path) == alias)
    {
        return true;
    }
    if resolved.components().any(|c| {
        aliases
            .split_whitespace()
            .any(|alias| c.as_os_str().eq_ignore_ascii_case(alias))
    }) {
        return true;
    }
    let (text, _) = answer(&path.display().to_string(), &["--help"]);
    text.contains(&words)
}

/// The full path the owner set for `host`'s CLI, when the rules name one.
fn owner_cli(host: &str) -> Option<PathBuf> {
    let project = bound_project().or_else(|| crate::system::env::current_dir().ok())?;
    let workspace = crate::project::workspace::workspace_root(&project).ok()?;
    let named = crate::system::env::var("NIGHTSHIFT_SHIFT")
        .ok()
        .filter(|n| !n.is_empty());
    let site = crate::project::site::Site::open(&workspace, named).ok()?;
    let path = crate::rules::rules_loader::in_force(&site)?
        .get_in("agents", &format!("cli.{host}"))
        .filter(|p| !p.is_empty())?;
    Some(PathBuf::from(path))
}

fn missing_words(host: &str, instead: Option<&Path>) -> String {
    let title = field(host, "TITLE")
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| host.to_owned());
    let names = cli_names(host).join(" or ");
    let set = format!("set agents.cli.{host} to its full path");
    match instead {
        Some(path) => format!(
            "The program at {} is not {title}. Install {title}'s CLI ({names}), put it on PATH, or {set}.",
            path.display()
        ),
        None => {
            format!("{title}'s CLI ({names}) is not installed or not on PATH. Install it, or {set}.")
        }
    }
}

/// Where `host`'s CLI is: the owner's path when they set one, else the first program of the
/// expected name or an alias that is this host's CLI. A host that names `BIN_HELP` skips a
/// program of that name that is not its CLI.
#[must_use]
pub fn found(host: &str) -> Found {
    let bin = field(host, "BIN").unwrap_or_default();
    if bin.is_empty() {
        return Found {
            path: None,
            instead: None,
            warning: None,
        };
    }
    if let Some(set) = owner_cli(host) {
        if process::on_path(&set.display().to_string()).is_some() {
            let warning = (!is_cli(host, &set)).then(|| {
                format!(
                    "{} is not {}'s CLI. {}",
                    set.display(),
                    field(host, "TITLE").unwrap_or_else(|| host.to_owned()),
                    missing_words(host, Some(&set))
                )
            });
            if warning.is_none() {
                return Found {
                    path: Some(set),
                    instead: None,
                    warning: None,
                };
            }
            return Found {
                path: None,
                instead: Some(set.clone()),
                warning,
            };
        }
        return Found {
            path: None,
            instead: None,
            warning: Some(format!(
                "agents.cli.{host} names {}, which is not a program that can be run. {}",
                set.display(),
                missing_words(host, None)
            )),
        };
    }
    let mut instead = None;
    let mut skipped = false;
    for name in cli_names(host) {
        for path in process::all_on_path(&name) {
            if is_cli(host, &path) {
                let warning = skipped.then(|| {
                    format!(
                        "{} is not {}'s CLI; using {}.",
                        instead
                            .as_ref()
                            .map(|p: &PathBuf| p.display().to_string())
                            .unwrap_or_else(|| bin.clone()),
                        field(host, "TITLE").unwrap_or_else(|| host.to_owned()),
                        path.display()
                    )
                });
                return Found {
                    path: Some(path),
                    instead,
                    warning,
                };
            }
            if instead.is_none() {
                instead = Some(path);
            }
            skipped = true;
        }
    }
    Found {
        path: None,
        warning: Some(missing_words(host, instead.as_deref())),
        instead,
    }
}

/// The program to start for `host`: its full path when it was found, else empty.
#[must_use]
pub fn cli_of(host: &str) -> String {
    found(host)
        .path
        .map(|p| p.display().to_string())
        .unwrap_or_default()
}

/// Why `host`'s CLI cannot be run; `None` when it can.
#[must_use]
pub fn cli_missing(host: &str) -> Option<String> {
    let found = found(host);
    found.path.is_none().then_some(found.warning).flatten()
}

/// What the probes say about one host's CLI. Each fact stands on its own: a CLI that is installed
/// stays installed whatever else is missing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Facts {
    pub host: String,
    pub title: String,
    /// The CLI's name, as the descriptor gives it.
    pub cli: String,
    /// The entry point found on `PATH`; `None` when the CLI is not installed.
    pub path: Option<PathBuf>,
    /// A program of the expected name that is not this host's CLI.
    pub instead: Option<PathBuf>,
    /// Why the program used is not the expected one, or why none is this host's.
    pub warning: Option<String>,
    pub version: Option<String>,
    /// `yes`, `no` or `unknown`.
    pub signed_in: &'static str,
    /// When the sign-in ends, as the CLI gives it; `None` when it says no date.
    pub signed_in_until: Option<String>,
    /// `None` when the host has no way to list models; an empty list when it listed none.
    pub listing: Option<Listing>,
}

/// How a caller lists a host's models: by asking its CLI, or from what it answered shortly before.
pub type ListModels<'a> =
    &'a dyn Fn(&dyn HostAdapter, &std::path::Path, &[(String, String)]) -> Option<Listing>;

/// Probe `host`'s CLI: its entry point, version, sign-in and, through `list`, its models, with
/// `env` added to the CLI's environment. `None` for a host that is not registered.
///
/// # Panics
/// The question for the version does.
#[must_use]
pub fn facts(host: &str, env: &[(String, String)], list: ListModels<'_>) -> Option<Facts> {
    let adapter = adapter(host)?;
    let get = |name| field(host, name).unwrap_or_default();
    let (bin, version_args, auth_args) = (get("BIN"), get("VERSION_ARGS"), get("AUTH_ARGS"));
    let title = Some(get("TITLE")).filter(|t| !t.is_empty());
    let looked = found(host);
    let mut facts = Facts {
        host: host.to_owned(),
        title: title.unwrap_or_else(|| host.to_owned()),
        cli: bin.clone(),
        path: looked.path,
        instead: looked.instead,
        warning: looked.warning,
        version: None,
        signed_in: "unknown",
        signed_in_until: None,
        listing: None,
    };
    let Some(path) = facts.path.clone() else {
        return Some(facts);
    };
    let program = path.display().to_string();
    // A version is told without the sign-in, which only one of the other questions uses at a time.
    let version = std::thread::scope(|scope| {
        let version = scope.spawn(|| probe_with(&program, &version_args, true, env));
        (facts.signed_in, facts.signed_in_until) = sign_in_state(&program, &auth_args, env);
        facts.listing = list(adapter, &path, env);
        version_token(&version.join().expect("no question of a CLI panics"))
    });
    facts.version = Some(version).filter(|v| !v.is_empty());
    Some(facts)
}

/// What the CLI at `program` says of its sign-in with `env`, asked with `auth_args`, and when that
/// sign-in ends.
fn sign_in_state(
    program: &str,
    auth_args: &str,
    env: &[(String, String)],
) -> (&'static str, Option<String>) {
    if auth_args.is_empty() {
        return (signed_in("", false), None);
    }
    let auth = probe_with(program, auth_args, true, env);
    (signed_in(&auth, true), sign_in_ends(&auth))
}

/// [`sign_in_state`] of the CLI of `host`.
#[must_use]
pub fn sign_in_with(host: &str, env: &[(String, String)]) -> (&'static str, Option<String>) {
    let auth_args = field(host, "AUTH_ARGS").unwrap_or_default();
    match found(host).path {
        Some(path) => sign_in_state(&path.display().to_string(), &auth_args, env),
        None => (signed_in("", false), None),
    }
}

/// The variables that `naming` of `host`'s descriptor names and this process carries, each emptied.
#[must_use]
pub fn emptied(host: &str, naming: &str) -> Vec<(String, String)> {
    field(host, naming)
        .unwrap_or_default()
        .split_whitespace()
        .filter(|name| crate::system::env::var_os(name).is_some_and(|value| !value.is_empty()))
        .map(|name| (name.to_owned(), String::new()))
        .collect()
}

fn env_set(host: &str) -> bool {
    field(host, "DETECT_ENV")
        .unwrap_or_default()
        .split_whitespace()
        .any(|name| crate::system::env::var_os(name).is_some_and(|v| !v.is_empty()))
}

/// Whether the environment names `host`, and no host that masks it.
#[must_use]
pub fn env_names(host: &str) -> bool {
    let masked = field(host, "DETECT_MASKED_BY").unwrap_or_default();
    !masked.split_whitespace().any(env_set) && env_set(host)
}

/// The host whose agent runs this command, as the environment names it.
#[must_use]
pub fn here() -> Option<&'static str> {
    names().into_iter().find(|host| env_names(host))
}

/// What a copy answers to that no host installed, such as a checkout's.
pub const ANY_HOST: &str = "any";

/// The host whose plugin directory holds the copy at `root`, or `any`.
#[must_use]
pub fn installing_host(root: &std::path::Path) -> String {
    let root = crate::system::fs::resolved_or_same(root);
    let home = crate::project::paths::home().map(|h| crate::system::fs::resolved(&h).unwrap_or(h));
    if let Some(home) = home {
        for name in names() {
            let Some(base) = field(name, "PLUGIN_DIR").filter(|b| !b.is_empty()) else {
                continue;
            };
            if root.starts_with(home.join(base)) {
                return name.to_owned();
            }
        }
    }
    crate::host::accounts::holder(&root)
        .unwrap_or(ANY_HOST)
        .to_owned()
}

/// The refusal a state-changing verb prints from a copy installed for another host: the copy and
/// its host, then where the right copy is.
#[must_use]
pub fn ownership_refusal(root: &std::path::Path, host: &str) -> String {
    let owner = installing_host(root);
    let shown = crate::system::fs::resolved_or_same(root);
    let repair = format!(
        "repair Use the copy installed for {host}, under the user profile's {} directory.",
        field(host, "PLUGIN_DIR").unwrap_or_default()
    );
    format!("refuse ownership this copy was installed for {owner} ({}); this session is {host}\n{repair}\n", shown.display())
}

/// The variable that names the host a command runs for, whatever else its environment says.
pub const HOST_ENV: &str = "NIGHTSHIFT_HOST";

/// The host this process runs under: `NIGHTSHIFT_HOST` when set, else the one host the
/// environment names, the copy's installing host breaking a tie, then a host that wins
/// detection. A terminal with no agent around it names none: what runs there is the copy's own
/// host's, and `unknown` only from a copy no host installed. Never from searching.
#[must_use]
pub fn env_host() -> String {
    if let Some(h) = crate::system::env::var(HOST_ENV)
        .ok()
        .filter(|h| !h.is_empty())
    {
        return h;
    }
    let named: Vec<&str> = names().into_iter().filter(|h| env_names(h)).collect();
    if let [one] = named.as_slice() {
        return (*one).to_owned();
    }
    let owner = crate::installed::plugin::root()
        .map_or_else(|| ANY_HOST.to_owned(), |r| installing_host(&r));
    if named.is_empty() {
        return if owner == ANY_HOST {
            "unknown".to_owned()
        } else {
            owner
        };
    }
    named
        .iter()
        .find(|h| **h == owner)
        .or_else(|| {
            named
                .iter()
                .find(|h| field(h, "DETECT_WINS").as_deref() == Some("1"))
        })
        .or(named.first())
        .map_or_default(|h| (*h).to_owned())
}

#[cfg(test)]
mod tests {
    use super::listed_models;
    #[cfg(unix)]
    use crate::system::process::Command;

    #[test]
    fn a_folder_a_program_does_not_trust_names_the_flag_that_trusts_it() {
        let said = "\u{26a0} Workspace Trust Required Cursor Agent can execute code";
        assert_eq!(
            super::trust_asked("cursor", said).as_deref(),
            Some("--trust")
        );
        assert_eq!(super::trust_asked("cursor", "Not logged in"), None);
        assert_eq!(super::trust_asked("codex", said), None);
    }

    /// A CLI that renews its sign-in after it has answered must not be cut off before it is saved.
    #[cfg(unix)]
    #[test]
    fn a_cli_finishes_what_it_is_doing_once_it_has_answered() {
        use std::os::unix::fs::PermissionsExt as _;
        let folder = std::env::temp_dir().join(format!("ns-finishes-{}", std::process::id()));
        std::fs::create_dir_all(&folder).expect("a folder");
        let saved = folder.join("saved");
        let cli = |name: &str, script: &str| {
            let file = folder.join(name);
            std::fs::write(&file, format!("#!/bin/sh\n{script}\n")).expect("a script");
            std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755))
                .expect("runnable");
            file
        };
        let closes = cli(
            "closes",
            &format!(
                "echo answer; cat >/dev/null; sleep 1; echo new >'{}'",
                saved.display()
            ),
        );
        // `sh` reads each script: a file just written can still be busy for `exec` on Linux while
        // another test thread forks.
        let closes = closes.display().to_string();
        let sh = std::path::Path::new("/bin/sh");
        let lines = super::exchange(sh, &[&closes], &[], "ask\n", |line| line == "answer");
        assert_eq!(lines, ["answer"]);
        assert!(saved.is_file(), "it was ended before it had finished");

        std::fs::remove_file(&saved).expect("removed");
        let asked = cli(
            "asked",
            &format!(
                "trap \"echo new >'{}'; exit 0\" TERM; echo ready; while :; do sleep 0.1; done",
                saved.display()
            ),
        );
        let limit = std::time::Duration::from_secs(20);
        let mut ask = Command::new(sh);
        ask.arg(&asked);
        let said = super::first_line(ask, "asked", limit);
        assert_eq!(said.as_deref(), Some("ready"));
        assert!(saved.is_file(), "it was killed without being asked to end");
        std::fs::remove_dir_all(&folder).expect("removed");
    }

    #[cfg(unix)]
    #[test]
    fn a_command_that_answers_and_stays_is_not_waited_for() {
        use std::time::{Duration, Instant};
        let sh = |script: &str| {
            let mut command = Command::new("sh");
            command.args(["-c", script]);
            command
        };
        let started = Instant::now();
        let limit = Duration::from_secs(20);
        assert_eq!(
            super::first_line(sh("echo; echo chat-1; exec sleep 20"), "sh", limit).as_deref(),
            Some("chat-1")
        );
        assert!(crate::system::clock::since(started) < Duration::from_secs(10));
        assert_eq!(
            super::first_line(sh("printf chat-2"), "sh", limit).as_deref(),
            Some("chat-2")
        );
        assert_eq!(
            super::first_line(sh("exec sleep 20"), "sh", Duration::from_millis(300)),
            None
        );
    }

    #[test]
    fn a_listed_name_drops_the_marks_that_say_which_model_is_in_use() {
        let models =
            listed_models("auto - Auto (default)\ncomposer-2.5 - Composer 2.5 (current)\n");
        let names: Vec<_> = models.iter().map(|m| m.label.as_deref()).collect();
        assert_eq!(names, [Some("Auto"), Some("Composer 2.5")]);
        assert!(models[0].default && !models[1].default);
    }
}
