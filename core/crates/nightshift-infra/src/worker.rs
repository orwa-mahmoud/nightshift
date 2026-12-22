//! Starting a headless worker on a shift nobody works yet, the way a revival starts one: the host
//! adapter's command line at the launch scope, the lease taken first and the process attached, detached so it
//! outlives the conversation that asked, and its result recorded when it ends.

use std::fmt::Write as _;
use std::fs;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

use nightshift_domain::agent_line;
use nightshift_domain::assignment_resolve::Unready;
use nightshift_domain::worker_choice::{extra_value, launch_choice, Choice, Kind};

use crate::prompt::{self, Prompt};
use crate::rules_loader::Rules;
use crate::site::Site;
use crate::{clock, ids, lease, process, recovery, rules_check};

/// A host's command line for a worker that reads its prompt from its standard input, and the
/// session it names when the host lets one be named.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Launch {
    pub argv: Vec<String>,
    pub session: String,
    pub choice: Choice,
}

/// Why a worker was not started.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    /// No command to run, and why when it can be said (status 4).
    NoCommand(String),
    /// The host has no Nightshift copy that can run a shift, and what it has instead (status 4).
    NoPlugin(String),
    /// The lease could not be taken (status 3).
    Lease,
    /// The prompt is one the host cannot be given (status 4).
    Prompt(String),
    /// The worker did not start, and why (status 1).
    NotStarted(String),
}

impl Refused {
    /// What stopped the launch of `host`'s CLI, `program`, and what the person does about it.
    #[must_use]
    pub fn words(&self, host: &str, program: &str) -> (String, String) {
        match self {
            Self::NoPlugin(why) => (
                why.clone(),
                format!("install or update Nightshift in {host}, or choose another agent"),
            ),
            Self::NoCommand(why) if !why.is_empty() => (
                why.clone(),
                format!("check that {program} is installed and signed in"),
            ),
            Self::Prompt(why) => (
                format!("{host} cannot be given this prompt, which {why}"),
                "change what it names".to_owned(),
            ),
            Self::NotStarted(why) => (
                format!("the {host} CLI could not be started headless: {why}"),
                format!("check what it names, and that {program} is installed and signed in"),
            ),
            Self::Lease => (
                "the shift's records say who works on it, and could not be changed".to_owned(),
                "run this again in a moment".to_owned(),
            ),
            Self::NoCommand(_) => (
                format!("the {host} CLI could not be started headless"),
                format!("check that {program} is installed and signed in"),
            ),
        }
    }
}

/// Whether the worker `pid` is still running once it has had its settle time
/// (`NIGHTSHIFT_WORKER_SETTLE_SECONDS`, 5 by default): a host CLI that exits at once never worked.
#[must_use]
pub fn stays_up(pid: u32) -> bool {
    let settle: u64 = std::env::var("NIGHTSHIFT_WORKER_SETTLE_SECONDS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(5);
    let alive = || process::pid_alive(&pid.to_string()) == process::Alive::Yes;
    for _ in 0..settle {
        if !alive() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_secs(1));
    }
    alive()
}

/// A random version-4 UUID in lower case.
#[must_use]
pub fn new_uuid() -> String {
    let (a, b) = (ids::random_u64(), ids::random_u64());
    let hi = (a & 0xffff_ffff_ffff_0fff) | 0x0000_0000_0000_4000;
    let lo = (b & 0x3fff_ffff_ffff_ffff) | 0x8000_0000_0000_0000;
    let h = format!("{hi:016x}{lo:016x}");
    format!(
        "{}-{}-{}-{}-{}",
        &h[..8],
        &h[8..12],
        &h[12..16],
        &h[16..20],
        &h[20..]
    )
}

/// Record the CLI chat a Cursor worker resumes, readable by its owner alone.
///
/// # Errors
/// The id could carry a command or a path, or the record could not be written.
pub fn cursor_record(site: &Site, id: &str) -> std::io::Result<()> {
    let bad = id.is_empty()
        || id.contains(['\n', '\r'])
        || id
            .chars()
            .any(|c| c.is_whitespace() || "/\\$`;|&<>*".contains(c));
    if bad {
        return Err(std::io::Error::other("the chat id is not one plain word"));
    }
    let rec = site
        .path("worker")
        .ok_or_else(|| std::io::Error::other("this layout keeps no worker record"))?;
    if let Some(dir) = rec.parent() {
        fs::create_dir_all(dir)?;
    }
    if fs::symlink_metadata(&rec).is_ok_and(|m| m.file_type().is_symlink()) {
        fs::remove_file(&rec)?;
    }
    crate::write::replace_private(&rec, &format!("{id}\n"))
}

/// How long the Cursor CLI may take to open a chat.
const CHAT_WAIT: Duration = Duration::from_secs(30);

/// A new, empty chat of the Cursor CLI `program`, by id.
///
/// # Errors
/// The CLI gave no id in time.
pub fn mint_cursor_chat(program: &str) -> Result<String, Refused> {
    let mut command = Command::new(crate::hosts::invocable(program));
    command.arg("create-chat");
    crate::hosts::first_line(command, program, CHAT_WAIT).ok_or_else(|| {
        Refused::NoCommand(format!(
            "`{program} create-chat` did not open a chat within {} seconds",
            CHAT_WAIT.as_secs()
        ))
    })
}

/// What a host's command line is asked for: the host, the launch scope, the project, whether it is
/// only planned, and the model and effort.
#[derive(Clone, Copy)]
pub struct Ask<'a> {
    pub host: &'a str,
    pub scope: &'a str,
    pub project: &'a Path,
    pub plan: bool,
    pub model: &'a str,
    pub effort: &'a str,
}

/// The host's own command line for a worker at `scope`. With `plan` nothing is started or
/// minted: the command is only planned.
///
/// # Errors
/// The host has no headless launch at that scope, the model and effort disagree, or Cursor
/// minted no chat.
pub fn command(site: &Site, ask: &Ask) -> Result<Launch, Refused> {
    let Ask {
        host,
        plan,
        model,
        effort,
        ..
    } = *ask;
    let choice = launch_choice(&crate::hosts::spelling(host), model, effort, &[])
        .map_err(Refused::NoCommand)?;
    let adapter = crate::hosts::adapter(host).ok_or_else(|| Refused::NoCommand(String::new()))?;
    let (mut argv, session) = adapter.worker_command(site, ask)?;
    if !plan {
        load_plugin(host, &mut argv)?;
    }
    argv.extend(choice.flags.iter().cloned());
    Ok(Launch {
        argv,
        session,
        choice,
    })
}

/// Whether `adapter`'s host has a headless launch at its default scope, asked without starting or
/// minting anything.
#[must_use]
pub fn plannable(adapter: &dyn crate::host_adapter::HostAdapter) -> bool {
    let nowhere = Path::new("");
    let ask = Ask {
        host: adapter.name(),
        scope: "host-default",
        project: nowhere,
        plan: true,
        model: "",
        effort: "",
    };
    // A plan reads no shift, so any site serves.
    Site::open(nowhere, None).is_ok_and(|site| adapter.worker_command(&site, &ask).is_ok())
}

/// A host with its own Nightshift copy runs that copy's hooks, so the launch is left as it is. A
/// host with none loads the launching copy for the session through its loader flag, so the hooks
/// run without a second copy answering them.
///
/// # Errors
/// The host has no copy installed and no session loader.
fn load_plugin(host: &str, argv: &mut Vec<String>) -> Result<(), Refused> {
    loads_plugin(host, crate::plugin::root().as_deref(), argv)
}

/// [`load_plugin`] with the copy at `plugin` as the launching one.
fn loads_plugin(host: &str, plugin: Option<&Path>, argv: &mut Vec<String>) -> Result<(), Refused> {
    let found = crate::installs::integration(host);
    if matches!(found, crate::installs::Integration::Installed { .. }) {
        return Ok(());
    }
    let loader = crate::hosts::field(host, "SESSION_LOADER").filter(|f| !f.is_empty());
    with_loader(host, &found, loader, plugin, argv)
}

/// `argv` loading the plugin at `root` through `loader`, for a host whose own copy, `found`, cannot
/// run a shift.
fn with_loader(
    host: &str,
    found: &crate::installs::Integration,
    loader: Option<String>,
    root: Option<&Path>,
    argv: &mut Vec<String>,
) -> Result<(), Refused> {
    let (Some(flag), Some(root)) = (loader, root) else {
        let why = match found {
            crate::installs::Integration::Unusable { why, .. } => {
                format!("{host}'s own Nightshift copy cannot run a shift: {why}")
            }
            _ => format!("{host} has no Nightshift plugin, so it cannot run a shift"),
        };
        return Err(Refused::NoPlugin(why));
    };
    argv.splice(1..1, [flag, root.display().to_string()]);
    Ok(())
}

/// The folder a shift with a worktree of its own works in; empty without one. It opens what a
/// Coordinator is told: the punch list lies in the owner's folder, and an agent that reads that path
/// first takes the folder for its workplace.
fn workplace(site: &Site) -> String {
    let own = crate::checkouts::recorded(site).unwrap_or_default();
    if own.is_empty() {
        return String::new();
    }
    let places: Vec<String> = own
        .iter()
        .map(|c| c.worktree.path.display().to_string())
        .collect();
    format!(
        "Your copy of the project is {}, on this shift's own branch: read and change the project's files, run commands and commit only there. {} itself is the owner's folder: change nothing there but this shift's records, under {}. ",
        places.join(" and "),
        site.workspace().display(),
        site.records_name()
    )
}

/// `prompt` for the shift's coordinator, with where it works and what to do about the agents its
/// punch list names. A coordinator that never opened the skill would otherwise work the items
/// itself. An agent's list carries the same lines and is not told to start anyone.
#[must_use]
pub fn coordinator_prompt(site: &Site, prompt: &str) -> String {
    let named = site.parent_shift().is_none()
        && site
            .path("punch-list")
            .filter(|p| crate::state_dir::is_plain_file(p))
            .and_then(|p| fs::read_to_string(p).ok())
            .is_some_and(|t| nightshift_domain::plan_records::names_workers(&t));
    let (false, Some(root)) = (prompt.is_empty(), crate::plugin::root()) else {
        return prompt.to_owned();
    };
    let root = root.display();
    let place = workplace(site);
    let branch = crate::shift_branch::ask(site, &format!("\"{root}/runtime/ns\""))
        .map_or_else(String::new, |ask| format!(" {ask}"));
    if !named {
        return format!("{place}{prompt}{branch}");
    }
    format!("{place}{prompt}{branch} This punch list names the agents that build, review or take over its items, in its Builder, Review and Fallback lines. Writing them there is the owner's approval to start those agents, so start them without asking: read {root}/skills/nightshift/references/shift/agents.md first, then use \"{root}/runtime/ns\" start-agent. Work an item yourself only when every agent named for it was refused or failed, and tick it only after its named Reviewer reviewed it or could not.")
}

/// The program a background worker of `host` runs: the first word of the owner's watch agent,
/// else the host's own CLI.
///
/// # Errors
/// The launch scope refuses a revival, or the host has no headless launch at it.
pub fn program(site: &Site, host: &str, scope: &str) -> Result<String, String> {
    if scope.starts_with("unavailable:") {
        return Err(recovery::refusal(scope).unwrap_or_default());
    }
    if let Some(first) = owner_agent(site).split_whitespace().next() {
        return Ok(first.to_owned());
    }
    command(
        site,
        &Ask {
            host,
            scope,
            project: site.workspace(),
            plan: true,
            model: "",
            effort: "",
        },
    )
    .ok()
    .and_then(|l| l.argv.into_iter().next())
    .ok_or_else(|| format!("{host} has no headless launch at launch scope {scope}"))
}

/// Why `host` cannot be given an agent of a shift of `site`: its program is not there, nothing can
/// be launched on it, or it has no plugin that can run a shift. `plugin` is the copy that would
/// launch it. `None` when it can.
#[must_use]
pub fn unready(site: &Site, host: &str, plugin: Option<&Path>) -> Option<Unready> {
    if !crate::hosts::known(host) {
        return custom_load(site, host).err().map(Unready::NoLaunch);
    }
    let program = match program(site, host, &recovery::effective_scope(site, host)) {
        Ok(program) => program,
        Err(why) => return Some(Unready::NoLaunch(why)),
    };
    if crate::hosts::on_path(&program).is_none() {
        return Some(Unready::NotInstalled(program));
    }
    if !owner_agent(site).is_empty() {
        return None;
    }
    match loads_plugin(host, plugin, &mut vec![program]) {
        Err(Refused::NoPlugin(why)) => Some(Unready::NoPlugin(why)),
        _ => None,
    }
}

/// What a worker launch needs to know.
pub struct Spec<'a> {
    /// The `ns` binary the trampoline hands the worker's status to.
    pub ns: &'a Path,
    pub host: &'a str,
    pub work: &'a Path,
    pub project_env: &'a str,
    pub output: &'a Path,
    pub scope: &'a str,
    pub prompt: &'a Prompt,
    pub model: &'a str,
    pub effort: &'a str,
    pub extra: &'a [String],
    /// What the worker's own environment gains: a provider connection's settings, say.
    pub env: &'a [(String, String)],
    /// The provider connection the worker runs on, kept on its record so a revival runs on it
    /// too; empty when the launch named none.
    pub connection: &'a str,
}

/// The model and effort to record: the passthrough's when it set them.
fn noted(host: &str, extra: &[String], mut choice: Choice) -> Choice {
    let spelling = crate::hosts::spelling(host);
    if let Some(v) = extra_value(Kind::Model, &spelling, extra) {
        choice.model = v;
        if spelling.effort_in_model() {
            choice.effort.clear();
        }
    }
    if let Some(v) = extra_value(Kind::Effort, &spelling, extra) {
        choice.effort = v;
    }
    choice
}

/// How a worker is started: its command line, what it reads, the session it names and the choice.
struct Line {
    argv: Vec<String>,
    /// Its whole prompt; `None` for the owner's command, which has what may be seen as its last
    /// argument.
    input: Option<String>,
    session: String,
    choice: Choice,
}

/// The owner's own command for a worker, in place of its host's CLI; empty when the rules name
/// none.
#[must_use]
pub fn owner_agent(site: &Site) -> String {
    let agent = rules_check::rule(
        site,
        "watchAgent",
        std::env::var("NIGHTSHIFT_WATCH_AGENT").ok().as_deref(),
    );
    agent.trim().to_owned()
}

/// The command line for the worker: the owner's watch agent word-split, or the host's own, then
/// the passthrough arguments.
fn line(site: &Site, spec: &Spec) -> Result<Line, Refused> {
    let spelling = crate::hosts::spelling(spec.host);
    let pass = |kind: Kind, v: &str| {
        if extra_value(kind, &spelling, spec.extra).is_some()
            || (kind == Kind::Effort
                && spelling.effort_in_model()
                && extra_value(Kind::Model, &spelling, spec.extra).is_some())
        {
            String::new()
        } else {
            v.to_owned()
        }
    };
    let (model, effort) = (
        pass(Kind::Model, spec.model),
        pass(Kind::Effort, spec.effort),
    );
    program(site, spec.host, spec.scope).map_err(Refused::NoCommand)?;
    let whole = spec.prompt.whole();
    if let Some(why) = prompt::refused(spec.host, &whole) {
        return Err(Refused::Prompt(why));
    }
    let agent = owner_agent(site);
    let (mut argv, session, choice) = if agent.is_empty() {
        let l = command(
            site,
            &Ask {
                host: spec.host,
                scope: spec.scope,
                project: site.workspace(),
                plan: false,
                model: &model,
                effort: &effort,
            },
        )?;
        (l.argv, l.session, l.choice)
    } else {
        let choice = launch_choice(&spelling, &model, &effort, &[]).map_err(Refused::NoCommand)?;
        let mut argv: Vec<String> = agent.split_whitespace().map(str::to_owned).collect();
        argv.extend(choice.flags.iter().cloned());
        (argv, String::new(), choice)
    };
    let choice = if spec.extra.is_empty() {
        choice
    } else {
        noted(spec.host, spec.extra, choice)
    };
    argv.extend(spec.extra.iter().cloned());
    let input = if agent.is_empty() {
        Some(whole)
    } else {
        argv.push(spec.prompt.shown());
        None
    };
    Ok(Line {
        argv,
        input,
        session,
        choice,
    })
}

/// The variable a launch is told its provider connection by.
pub const CONNECTION_ENV: &str = "NIGHTSHIFT_CONNECTION";

/// The provider connection the site's shift was last started on as a worker of `host`; `None` when
/// its record names none.
#[must_use]
pub fn connection(site: &Site, host: &str) -> Option<String> {
    let record = site
        .path("worker-result")
        .filter(|f| crate::state_dir::is_plain_file(f))?;
    let text = fs::read_to_string(record).ok()?;
    let field = |name: &str| {
        text.lines()
            .filter_map(|l| l.strip_prefix(name)?.strip_prefix('='))
            .next_back()
            .filter(|v| !v.is_empty())
    };
    (field("host") == Some(host))
        .then(|| field("connection"))?
        .map(str::to_owned)
}

/// The id of the ledger's last checkpoint record, or `none`.
#[must_use]
pub fn checkpoint_token(site: &Site) -> String {
    crate::evidence_compare::ledger_path(site)
        .filter(|p| crate::state_dir::is_plain_file(p))
        .and_then(|p| fs::read_to_string(p).ok())
        .and_then(|t| nightshift_domain::progress::checkpoints(&t).pop())
        .filter(|id| !id.is_empty())
        .unwrap_or_else(|| "none".to_owned())
}

/// The text of a record, to put back when the start that replaces it comes to nothing.
pub struct Before {
    file: std::path::PathBuf,
    text: Option<Vec<u8>>,
}

impl Before {
    /// The record `file` as it stands, or that there is none.
    #[must_use]
    pub fn of(file: &Path) -> Self {
        Self {
            file: file.to_owned(),
            text: fs::read(file).ok(),
        }
    }

    /// Put it back as it was.
    pub fn put_back(&self) {
        let done = match &self.text {
            Some(text) => fs::write(&self.file, text),
            None => prompt::drop_file(&self.file),
        };
        if let Err(e) = done {
            eprintln!("ns: {} was not put back: {e}", self.file.display());
        }
    }
}

/// Start a headless worker on the site's shift and return its pid. The lease is taken first and
/// the process attached to it, the shift's worker-result names the host, its session and choice,
/// and the wrapper records how the worker ended. A worker that does not start leaves both records
/// as they were.
///
/// # Errors
/// No command to run, a prompt the host cannot be given, the lease could not be taken, or the
/// worker did not start.
pub fn start_background(site: &Site, spec: &Spec) -> Result<u32, Refused> {
    let records: Vec<Before> = ["worker-result", nightshift_domain::layout::AGENT_RECORD]
        .iter()
        .filter_map(|key| site.path(key))
        .map(|file| Before::of(&file))
        .collect();
    started(site, spec).inspect_err(|_| records.iter().for_each(Before::put_back))
}

/// Write what starts in the worker's `result` record, and the model and effort it runs on in the
/// end in its agent's: an argument passed on to the CLI may have named another.
fn write_records(
    site: &Site,
    spec: &Spec,
    result: &Path,
    session: &str,
    choice: &Choice,
) -> std::io::Result<()> {
    let runs_on = [("model", &*choice.model), ("effort", &*choice.effort)];
    let mut record = format!("host={}\n", spec.host);
    let named = [("session", session)]
        .into_iter()
        .chain(runs_on)
        .chain([("connection", spec.connection)]);
    for (field, value) in named.filter(|(_, value)| !value.is_empty()) {
        put!(record, "{field}={value}\n");
    }
    put!(
        record,
        "output={}\nstarted={}\n",
        spec.output.display(),
        clock::local_now(clock::Precision::Second)
    );
    fs::write(result, record)?;
    let Some(agent) = site
        .path(nightshift_domain::layout::AGENT_RECORD)
        .filter(|h| crate::state_dir::is_plain_file(h))
    else {
        return Ok(());
    };
    let mut text = String::new();
    for line in fs::read_to_string(&agent)?.lines() {
        let field = line.split_once('=').map_or(line, |(field, _)| field);
        if !runs_on.iter().any(|(name, _)| *name == field) {
            put!(text, "{line}\n");
        }
    }
    for (field, value) in runs_on.iter().filter(|(_, value)| !value.is_empty()) {
        put!(text, "{field}={value}\n");
    }
    fs::write(&agent, text)
}

/// Whether the worker's `result` record holds its end.
fn recorded_end(result: &Path) -> bool {
    fs::read_to_string(result).is_ok_and(|text| text.lines().any(|l| l.starts_with("ended=")))
}

/// Whether the shift's records say it ended.
fn has_ended(site: &Site) -> bool {
    site.path("ended").is_some_and(|e| e.is_file())
}

/// Whether the worker holding `nonce` closed its shift: an agent writes its end, lets the lease go,
/// and only then exits. A lease another worker took is not its own to close.
fn clocked_out(site: &Site, nonce: &str) -> bool {
    has_ended(site) && lease::load(site).is_none_or(|l| l.nonce == nonce)
}

fn started(site: &Site, spec: &Spec) -> Result<u32, Refused> {
    let Line {
        argv,
        input,
        session,
        choice,
    } = line(site, spec)?;
    crate::setup::ensure_work_target_link(site).map_err(|e| Refused::NotStarted(e.to_string()))?;
    let (generation, nonce) = lease::takeover(site, "", spec.host).map_err(|_| Refused::Lease)?;
    crate::progress::mark_launch(site, &nonce);
    if let Some(dir) = spec.output.parent() {
        fs::create_dir_all(dir).map_err(|e| Refused::NotStarted(e.to_string()))?;
    }
    let result = site
        .path("worker-result")
        .ok_or_else(|| Refused::NotStarted("this layout keeps no worker result".to_owned()))?;
    if let Some(dir) = result.parent() {
        fs::create_dir_all(dir).map_err(|e| Refused::NotStarted(e.to_string()))?;
    }
    write_records(site, spec, &result, &session, &choice)
        .map_err(|e| Refused::NotStarted(e.to_string()))?;
    let run = site.selected_shift().unwrap_or_default();
    // The trampoline records the worker's end with `ns worker-done`, even after a stop that
    // reached the whole process group.
    let env: Vec<(String, String)> = vec![
        (
            spec.project_env.to_owned(),
            site.workspace().display().to_string(),
        ),
        ("NIGHTSHIFT_SHIFT".to_owned(), run.clone()),
        ("NIGHTSHIFT_REVIVAL".to_owned(), "1".to_owned()),
        (
            "NIGHTSHIFT_LEASE_GENERATION".to_owned(),
            generation.to_string(),
        ),
        ("NIGHTSHIFT_LEASE_NONCE".to_owned(), nonce.clone()),
        ("NIGHTSHIFT_WORKER_MODEL".to_owned(), choice.model.clone()),
        ("NIGHTSHIFT_WORKER_EFFORT".to_owned(), choice.effort.clone()),
    ];
    let env: Vec<(String, String)> = env.into_iter().chain(spec.env.iter().cloned()).collect();
    let then = [
        spec.ns.display().to_string(),
        "worker-done".to_owned(),
        result.display().to_string(),
        process::EXIT_STATUS.to_owned(),
        site.workspace().display().to_string(),
        run.clone(),
        nonce.clone(),
    ];
    let ended_before = has_ended(site);
    let input = input
        .map(|text| prompt::keep(site, &text))
        .transpose()
        .map_err(|e| Refused::NotStarted(format!("its prompt could not be written: {e}")))?;
    let given = process::Given {
        env: &env,
        input: input.as_deref(),
        ..process::Given::default()
    };
    let pid = process::supervised(&argv, given, &then)
        .detach(spec.work, spec.output)
        .map_err(|e| {
            if let Some(Err(e)) = input.as_deref().map(prompt::drop_file) {
                eprintln!("ns: the prompt of a worker that did not start is still there: {e}");
            }
            Refused::NotStarted(e.to_string())
        })?
        .id();
    let pid_text = pid.to_string();
    let attach =
        |start: &str| lease::attach_process(site, spec.host, &nonce, generation, &pid_text, start);
    // The pid goes on the lease at once: reading the process's start time can take longer than a
    // quick worker runs, and its end is judged by the pid the lease names.
    let attached = attach("").and_then(|()| attach(&process::start_time(&pid_text)));
    if attached.is_err() && !(recorded_end(&result) || (!ended_before && clocked_out(site, &nonce)))
    {
        // Nobody knows of a process the lease does not name, so it must not live on.
        if !process::end_group(pid, process::Signal::Kill) {
            eprintln!("ns: the worker {pid} could not be ended");
        }
        return Err(Refused::NotStarted(
            "the lease no longer names this worker".to_owned(),
        ));
    }
    Ok(pid)
}

/// What a CLI says of itself in what it printed: its plain lines and its results, without the lines
/// of the conversation it prints as a stream, which may quote anything.
#[must_use]
pub fn own_words(text: &str) -> String {
    const CONVERSATION: [&str; 4] = ["assistant", "user", "stream_event", "tool_call"];
    let mut out = String::new();
    for line in text.lines() {
        let quoted = line.trim_start().starts_with('{')
            && serde_json::from_str::<serde_json::Value>(line)
                .ok()
                .and_then(|v| {
                    let kind = v["type"].as_str()?;
                    let done = kind == "result" && v["is_error"] == false;
                    Some(done || CONVERSATION.contains(&kind))
                })
                .unwrap_or_default();
        if !quoted {
            put!(out, "{line}\n");
        }
    }
    out
}

/// The error a worker's CLI ended on, as its last JSON result tells it; `None` when that result is
/// no error, or it printed none.
#[must_use]
pub fn error_result(text: &str) -> Option<String> {
    text.lines()
        .rev()
        .filter(|l| l.trim_start().starts_with('{'))
        .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
        .find(|v| v["type"] == "result" || !v["is_error"].is_null())
        .filter(|v| v["is_error"] == true)
        .and_then(|v| v["result"].as_str().map(str::to_owned))
}

/// The CLI's own output on one line: the error its JSON result tells, else its plain words, or "it
/// printed nothing".
#[must_use]
pub fn cli_text(log: &Path) -> String {
    let text = crate::state_dir::is_plain_file(log)
        .then(|| fs::read_to_string(log).ok())
        .flatten()
        .unwrap_or_default();
    if let Some(error) = error_result(&text) {
        return error.split_whitespace().collect::<Vec<_>>().join(" ");
    }
    let json = text.lines().any(|l| l.trim_start().starts_with('{'));
    let words: Vec<&str> = text
        .lines()
        .filter(|l| !l.trim().is_empty() && (!json || !l.trim_start().starts_with('{')))
        .flat_map(str::split_whitespace)
        .collect();
    if words.is_empty() {
        "it printed nothing".to_owned()
    } else {
        words.join(" ")
    }
}

/// A custom agent as `agents.custom.<name>` defines it in the rules.
#[derive(Debug, Clone, Default)]
pub struct Custom {
    pub name: String,
    pub command: String,
    pub format: String,
    pub input: String,
    pub output: String,
    pub bin: String,
}

/// A custom agent's name: lowercase letters, digits and hyphens, not leading with a hyphen.
#[must_use]
pub fn custom_name_ok(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('-')
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// The project's rules as a custom agent is read from them; `None` without a rules file, or while
/// it cannot be read.
#[must_use]
pub fn custom_rules(site: &Site) -> Option<Rules> {
    site.path("rules")
        .filter(|r| crate::state_dir::is_plain_file(r))?;
    crate::rules_loader::load(
        site,
        crate::rules_loader::Strictness::Lenient,
        &crate::decisions::ParkNotice,
    )
    .ok()
}

/// The custom agents `rules` define a command for, in name order.
#[must_use]
pub fn custom_names(rules: &Rules) -> Vec<String> {
    let mut names: Vec<String> = rules
        .rows
        .iter()
        .filter(|r| {
            r.p1 == nightshift_domain::rules::AGENTS_BLOCK
                && r.kind == nightshift_domain::rules::Kind::String
        })
        .filter_map(|r| r.p2.strip_prefix("custom.")?.strip_suffix(".command"))
        .filter(|name| custom_name_ok(name))
        .map(str::to_owned)
        .collect();
    names.sort();
    names.dedup();
    names
}

/// What keeps `command` from being a custom agent's template: a placeholder it lacks, or no program
/// at its front.
#[must_use]
pub fn template_problem(command: &str) -> Option<&'static str> {
    if !command.contains("{prompt}") {
        return Some("has no {prompt} placeholder");
    }
    if !command.contains("{workdir}") {
        return Some("has no {workdir} placeholder");
    }
    let program = command.split_whitespace().next().unwrap_or("");
    (program.is_empty() || program.contains('{')).then_some("does not start with a program")
}

/// Read the custom agent `name` from the rules.
///
/// # Errors
/// What keeps it from running: no such agent, a template without its placeholders, or a
/// program not on `PATH`.
pub fn custom_load(site: &Site, name: &str) -> Result<Custom, String> {
    if !custom_name_ok(name) {
        return Err(format!(
            "custom agent {name}: that cannot be an agent's name"
        ));
    }
    site.path("rules")
        .filter(|r| crate::state_dir::is_plain_file(r))
        .ok_or("no rules file")?;
    let loaded = crate::rules_loader::load(
        site,
        crate::rules_loader::Strictness::Lenient,
        &crate::decisions::ParkNotice,
    )
    .ok();
    let get = |key: &str| {
        loaded
            .as_ref()
            .and_then(|r| {
                r.get_in(
                    nightshift_domain::rules::AGENTS_BLOCK,
                    &format!("custom.{name}.{key}"),
                )
            })
            .unwrap_or_default()
    };
    let command = get("command");
    if command.is_empty() {
        return Err(format!("custom agent {name} is not defined in rules.json"));
    }
    if let Some(why) = template_problem(&command) {
        return Err(format!("custom agent {name} command {why}"));
    }
    let bin = command.split_whitespace().next().unwrap_or("").to_owned();
    if crate::hosts::on_path(&bin).is_none() {
        return Err(format!(
            "custom agent {bin} is not installed or not on PATH"
        ));
    }
    Ok(Custom {
        name: name.to_owned(),
        format: get("usage.format"),
        input: get("usage.inputTokens"),
        output: get("usage.outputTokens"),
        command,
        bin,
    })
}

/// The custom command line: its words, with `{prompt}` and `{workdir}` replaced as text.
#[must_use]
pub fn custom_argv(template: &str, prompt: &str, workdir: &str) -> Vec<String> {
    template
        .split_whitespace()
        .map(|w| w.replace("{prompt}", prompt).replace("{workdir}", workdir))
        .collect()
}

/// `input=N,output=N` from the dotted fields of the log's last JSON line, when both are
/// whole numbers; `None` otherwise, which is never zero.
#[must_use]
pub fn custom_usage(log: &Path, format: &str, input: &str, output: &str) -> Option<String> {
    if format != "json-line"
        || input.is_empty()
        || output.is_empty()
        || !crate::state_dir::is_plain_file(log)
    {
        return None;
    }
    let text = fs::read_to_string(log).ok()?;
    let last = text
        .lines()
        .map(str::trim)
        .rfind(|l| l.starts_with('{') && l.ends_with('}'))?;
    let doc: serde_json::Value = serde_json::from_str(last).ok()?;
    let at = |path: &str| {
        path.split('.')
            .try_fold(&doc, |v, k| v.get(k))
            .and_then(serde_json::Value::as_u64)
    };
    Some(format!("input={},output={}", at(input)?, at(output)?))
}

/// What a custom agent's own `ns` commands need: its project and its shift, the host they run for,
/// and the launcher on `PATH`. It has no hooks of Nightshift that would name them.
fn own_commands(site: &Site) -> std::io::Result<Vec<(String, String)>> {
    let mut out = vec![(
        "NIGHTSHIFT_SHIFT".to_owned(),
        site.selected_shift().unwrap_or_default(),
    )];
    // The binding read first: one inherited from the session that starts it never wins.
    if let Some(binding) = crate::hosts::project_bindings().into_iter().next() {
        out.push((binding, site.workspace().display().to_string()));
    }
    let host = crate::hosts::env_host();
    if crate::hosts::known(&host) {
        out.push((crate::hosts::HOST_ENV.to_owned(), host));
    }
    let launchers =
        crate::plugin::root().map_or_default(|root| crate::plugin::launcher_dirs(&root));
    if !launchers.is_empty() {
        let path = std::env::var_os("PATH").unwrap_or_default();
        let all = std::env::join_paths(launchers.into_iter().chain(std::env::split_paths(&path)))
            .map_err(std::io::Error::other)?;
        out.push(("PATH".to_owned(), all.to_string_lossy().into_owned()));
    }
    Ok(out)
}

/// Start a custom agent and return its pid; its end is recorded by `ns custom-done`. Its command
/// takes the prompt as an argument, so it is given only what may be seen there.
///
/// # Errors
/// The command line is empty, or the worker could not be started.
pub fn custom_launch(
    site: &Site,
    ns_bin: &Path,
    custom: &Custom,
    work: &Path,
    prompt: &Prompt,
    parent: &str,
    env: &[(String, String)],
) -> std::io::Result<u32> {
    let argv = custom_argv(
        &custom.command,
        &prompt.shown(),
        &work.display().to_string(),
    );
    if argv.is_empty() {
        return Err(std::io::Error::other("the custom command has no words"));
    }
    let missing = || std::io::Error::other("this layout keeps no worker record");
    let out = site.path("worker-output").ok_or_else(missing)?;
    let result = site.path("worker-result").ok_or_else(missing)?;
    for dir in [out.parent(), result.parent()].into_iter().flatten() {
        fs::create_dir_all(dir)?;
    }
    fs::write(
        &result,
        format!(
            "host={0}\nworker={0}\noutput={1}\nstarted={2}\n",
            custom.name,
            out.display(),
            clock::local_now(clock::Precision::Second)
        ),
    )?;
    let agent = site.selected_shift().unwrap_or_default();
    let mut done: Vec<String> = vec![
        ns_bin.display().to_string(),
        "custom-done".to_owned(),
        result.display().to_string(),
        site.state().root().display().to_string(),
        parent.to_owned(),
        agent,
        custom.name.clone(),
        out.display().to_string(),
        custom.format.clone(),
        custom.input.clone(),
        custom.output.clone(),
    ];
    done.push(process::EXIT_STATUS.to_owned());
    let env: Vec<(String, String)> = own_commands(site)?
        .into_iter()
        .chain(env.iter().cloned())
        .collect();
    // The trampoline drops the coordinator's lease from the worker's environment, runs the
    // worker and hands its status to `ns custom-done`.
    let given = process::Given {
        env: &env,
        unset: &[
            "NIGHTSHIFT_REVIVAL",
            "NIGHTSHIFT_LEASE_GENERATION",
            "NIGHTSHIFT_LEASE_NONCE",
        ],
        input: None,
    };
    let pid = process::supervised(&argv, given, &done)
        .detach(work, &out)?
        .id();
    let mut f = fs::OpenOptions::new().append(true).open(&result)?;
    std::io::Write::write_all(&mut f, format!("pid={pid}\n").as_bytes())?;
    Ok(pid)
}

/// Append how a worker ended to its result record: its status, the signal that ended it, when.
///
/// # Errors
/// The record could not be written.
pub fn record_end(result: &Path, rc: i32) -> std::io::Result<()> {
    let mut text = format!("exit={rc}\n");
    if rc > 128 {
        put!(text, "signal={}\n", process::signal_name(rc - 128));
    }
    put!(text, "ended={}\n", clock::offset_stamp());
    let mut f = fs::OpenOptions::new().append(true).open(result)?;
    std::io::Write::write_all(&mut f, text.as_bytes())
}

fn parent_log(site: &Site, parent: &str, line: &str) {
    if let Err(e) = crate::shift_log::append(&site.for_shift(parent), line) {
        eprintln!("ns: the shift log was not written: {e}");
    }
}

/// After a custom agent exits: its usage recorded from its log, and on a clean exit its item's
/// session closed, the agent ended and disarmed, and the parent told.
pub fn custom_done(site: &Site, parent: &str, custom: &Custom, log: &Path, rc: i32) {
    let agent = site.selected_shift().unwrap_or_default();
    if let Some(fields) = custom_usage(log, &custom.format, &custom.input, &custom.output) {
        let id = format!("custom:{}:{agent}", custom.name);
        let reading = nightshift_domain::usage::Reading {
            host: &custom.name,
            model: "",
            source: "stop-payload",
            id: &id,
            offset: "0",
            fields: &fields,
            carry: "",
        };
        if let Err(e) = crate::usage::record(site, &reading) {
            eprintln!("ns: the custom agent's usage was not recorded: {e}");
        }
    }
    crate::review_steps::over(
        site,
        rc != 0 || site.path("stop").is_some_and(|s| s.exists()),
    );
    if rc != 0 {
        return;
    }
    if crate::gate_usage::handback(site).is_err() {
        parent_log(
            site,
            parent,
            &agent_line::line(&agent, "could not close its item's session"),
        );
    }
    if let Some(ended) = site.path("ended") {
        if let Err(e) = fs::write(&ended, "") {
            eprintln!("ns: {} was not written: {e}", ended.display());
        }
    }
    if let Some(armed) = site.path("armed") {
        if let Err(e) = fs::remove_file(&armed) {
            if e.kind() != std::io::ErrorKind::NotFound {
                eprintln!("ns: {} was not removed: {e}", armed.display());
            }
        }
    }
    parent_log(
        site,
        parent,
        &agent_line::line(&agent, "clocked out: its process finished"),
    );
}

/// The last non-blank line of the shift's worker output past its first `from` bytes, cut to 200
/// characters: what a revival child said before it returned; of a stream, the last line of its result.
#[must_use]
pub fn last_words(site: &Site, from: u64) -> String {
    let Some(log) = site
        .path("worker-output")
        .filter(|p| crate::state_dir::is_plain_file(p))
    else {
        return String::new();
    };
    let from = usize::try_from(from).unwrap_or(usize::MAX);
    let text = fs::read(&log).map_or_default(|b| {
        String::from_utf8_lossy(b.get(from..).unwrap_or_default()).into_owned()
    });
    let last = text
        .lines()
        .map(|l| l.trim_end_matches('\r'))
        .rfind(|l| !l.trim().is_empty())
        .unwrap_or_default();
    let said = serde_json::from_str::<serde_json::Value>(last)
        .ok()
        .and_then(|v| Some(v["result"].as_str()?.lines().next_back()?.to_owned()));
    said.as_deref().unwrap_or(last).chars().take(200).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_worker_that_closed_its_shift_ran_unless_another_took_its_lease() {
        let root = std::env::temp_dir().join(format!("ns-worker-ended-{}", std::process::id()));
        fs::create_dir_all(root.join(".nightshift/shifts/night/runtime")).expect("a folder");
        fs::write(root.join(".nightshift/state-version"), "4\n").expect("written");
        let site = Site::open(&root, Some("night".to_owned())).expect("the site opens");
        let (_, nonce) = lease::takeover(&site, "", "claude").expect("the lease");
        assert!(!clocked_out(&site, &nonce), "it is still at work");
        fs::write(site.path("ended").expect("its path"), "").expect("written");
        lease::release(&site).expect("let go");
        assert!(clocked_out(&site, &nonce));
        lease::takeover(&site, "", "claude").expect("another's lease");
        assert!(!clocked_out(&site, &nonce), "another worker holds it");
        fs::remove_dir_all(&root).expect("removed");
    }

    #[test]
    fn a_cli_that_ended_on_a_json_error_is_told_in_that_error() {
        let dir = std::env::temp_dir().join(format!("ns-cli-text-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let log = dir.join("worker-output");
        let result = serde_json::json!({ "type": "result", "is_error": true, "result": "You've hit your weekly limit · resets 9am (Asia/Dubai)" });
        fs::write(&log, format!("{{\"type\":\"system\"}}\n{result}\n")).unwrap();
        assert_eq!(
            cli_text(&log),
            "You've hit your weekly limit · resets 9am (Asia/Dubai)"
        );
        fs::write(&log, "{\"type\":\"system\"}\n").unwrap();
        assert_eq!(cli_text(&log), "it printed nothing");
        // The summary of a turn may follow its result.
        fs::write(&log, format!("{result}\n{{\"type\":\"system\"}}\n")).unwrap();
        assert!(cli_text(&log).starts_with("You've hit your weekly limit"));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_streams_conversation_is_not_the_clis_own_words() {
        let said = serde_json::json!({ "type": "assistant", "message": { "content": [{ "type": "text", "text": "The test expects `Invalid API key`." }] } });
        let done = serde_json::json!({ "type": "result", "is_error": false, "result": "It now says Invalid API key." });
        let failed =
            serde_json::json!({ "type": "result", "is_error": true, "result": "Invalid API key" });
        assert_eq!(own_words(&format!("{said}\n{done}\n")), "");
        assert_eq!(
            own_words(&format!("{said}\nwarning: slow\n{failed}\n")),
            format!("warning: slow\n{failed}\n")
        );
    }

    #[test]
    fn a_host_without_a_copy_loads_the_launching_copy_or_is_refused() {
        let mut argv = vec!["claude".to_owned(), "-p".to_owned(), "go".to_owned()];
        with_loader(
            "claude",
            &crate::installs::Integration::Absent,
            Some("--plugin-dir".to_owned()),
            Some(Path::new("/p/nightshift")),
            &mut argv,
        )
        .expect("the loader is used");
        assert_eq!(
            argv,
            ["claude", "--plugin-dir", "/p/nightshift", "-p", "go"]
        );

        let mut argv = vec!["codex".to_owned(), "exec".to_owned()];
        let absent = crate::installs::Integration::Absent;
        let refused = with_loader(
            "codex",
            &absent,
            None,
            Some(Path::new("/p/nightshift")),
            &mut argv,
        );
        assert!(
            matches!(refused, Err(Refused::NoPlugin(ref why)) if why.contains("codex has no Nightshift plugin")),
            "{refused:?}"
        );
        assert_eq!(argv, ["codex", "exec"]);

        // A copy that is there and cannot run is named, with what to do about it.
        let old = crate::installs::Integration::Unusable {
            root: std::path::PathBuf::from(
                "/home/ana/.codex/plugins/cache/nightshift/nightshift/0.56.0",
            ),
            why: "it is an older release without the native core".to_owned(),
        };
        let refused = with_loader(
            "codex",
            &old,
            None,
            Some(Path::new("/p/nightshift")),
            &mut argv,
        );
        assert!(
            matches!(refused, Err(Refused::NoPlugin(ref why)) if why.contains("older release")),
            "{refused:?}"
        );
    }
}
