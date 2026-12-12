//! Starting a headless worker on a run nobody works yet, the way a revival starts one: each host's
//! command line at the launch scope, the lease taken first and the process attached, detached so it
//! outlives the conversation that asked, and its result recorded when it ends.

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use nightshift_domain::worker_choice::{extra_value, launch_choice, Choice, Kind};

use crate::site::Site;
use crate::{clock, ids, lease, process, recovery, rules_check};

/// Runs the worker, then hands its status to `ns worker-done`.
const WRAPPER: &str = "ns=\"$1\"; result=\"$2\"; shift 2; trap : TERM INT HUP; \"$@\"; rc=$?; \"$ns\" worker-done \"$result\" \"$rc\"; exit \"$rc\"";

/// A host's command line for a worker, and the session it names when the host lets one be named.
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
    /// The lease could not be taken (status 3).
    Lease,
    /// The worker did not start (status 1).
    NotStarted(String),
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

/// Put the choice's flags just before the prompt, the last word.
fn insert(argv: &mut Vec<String>, flags: &[String]) {
    if flags.is_empty() {
        return;
    }
    let prompt = argv.pop().unwrap_or_default();
    argv.extend(flags.iter().cloned());
    argv.push(prompt);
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

fn mint_cursor_chat() -> Option<String> {
    let out = Command::new("agent")
        .arg("create-chat")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    let id: String = String::from_utf8_lossy(&out.stdout)
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    (!id.is_empty()).then_some(id)
}

/// What a host's command line is asked for: the host, the launch scope, the project, the prompt,
/// whether it is only planned, and the model and effort.
#[derive(Clone, Copy)]
pub struct Ask<'a> {
    pub host: &'a str,
    pub scope: &'a str,
    pub project: &'a Path,
    pub prompt: &'a str,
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
        scope,
        project,
        prompt,
        plan,
        model,
        effort,
    } = *ask;
    let project = project.display().to_string();
    let choice = |h: &str| launch_choice(h, model, effort, &[]).map_err(Refused::NoCommand);
    let (mut argv, session, choice) = match host {
        "claude" if scope == "host-default" => {
            let session = if plan { String::new() } else { new_uuid() };
            let mut argv = vec!["claude".to_owned(), "--add-dir".to_owned(), project];
            if !session.is_empty() {
                argv.extend(["--session-id".to_owned(), session.clone()]);
            }
            argv.extend(["-p".to_owned(), prompt.to_owned()]);
            (argv, session, choice("claude")?)
        }
        "codex" if scope == "host-default" || scope.starts_with("recorded:") => {
            let mut argv = vec!["codex".to_owned(), "exec".to_owned()];
            if let Some(s) = scope.strip_prefix("recorded:") {
                argv.extend(["-s".to_owned(), s.to_owned()]);
            }
            argv.extend(["--add-dir".to_owned(), project, prompt.to_owned()]);
            (argv, String::new(), choice("codex")?)
        }
        "cursor" if scope == "host-default" => {
            let c = choice("cursor")?;
            let minted = if plan {
                "chat".to_owned()
            } else {
                let id = mint_cursor_chat().ok_or_else(|| Refused::NoCommand(String::new()))?;
                cursor_record(site, &id).map_err(|_| Refused::NoCommand(String::new()))?;
                id
            };
            let session = if plan { String::new() } else { minted.clone() };
            let argv = vec![
                "agent".to_owned(),
                format!("--resume={minted}"),
                "-p".to_owned(),
                "--workspace".to_owned(),
                project,
                "--output-format".to_owned(),
                "stream-json".to_owned(),
                prompt.to_owned(),
            ];
            (argv, session, c)
        }
        "antigravity" if scope == "host-default" => {
            let argv = vec![
                "agy".to_owned(),
                "--add-dir".to_owned(),
                project,
                format!("-p={prompt}"),
            ];
            (argv, String::new(), choice("antigravity")?)
        }
        _ => return Err(Refused::NoCommand(String::new())),
    };
    insert(&mut argv, &choice.flags);
    Ok(Launch {
        argv,
        session,
        choice,
    })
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
    let agent = rules_check::rule(
        site,
        "watchAgent",
        std::env::var("NIGHTSHIFT_WATCH_AGENT").ok().as_deref(),
    );
    if let Some(first) = agent.split_whitespace().next() {
        return Ok(first.to_owned());
    }
    command(
        site,
        &Ask {
            host,
            scope,
            project: site.workspace(),
            prompt: "",
            plan: true,
            model: "",
            effort: "",
        },
    )
    .ok()
    .and_then(|l| l.argv.into_iter().next())
    .ok_or_else(|| format!("{host} has no headless launch at launch scope {scope}"))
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
    pub prompt: &'a str,
    pub model: &'a str,
    pub effort: &'a str,
    pub extra: &'a [String],
}

/// The model and effort to record: the passthrough's when it set them.
fn noted(host: &str, extra: &[String], mut choice: Choice) -> Choice {
    if let Some(v) = extra_value(Kind::Model, host, extra) {
        choice.model = v;
        if host == "cursor" {
            choice.effort.clear();
        }
    }
    if let Some(v) = extra_value(Kind::Effort, host, extra) {
        choice.effort = v;
    }
    choice
}

/// The command line for the worker: the owner's watch agent word-split, or the host's own; the
/// passthrough arguments just before the prompt.
fn argv(site: &Site, spec: &Spec) -> Result<(Vec<String>, String, Choice), Refused> {
    let pass = |kind: Kind, v: &str| {
        if extra_value(kind, spec.host, spec.extra).is_some()
            || (kind == Kind::Effort
                && spec.host == "cursor"
                && extra_value(Kind::Model, "cursor", spec.extra).is_some())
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
    let agent = rules_check::rule(
        site,
        "watchAgent",
        std::env::var("NIGHTSHIFT_WATCH_AGENT").ok().as_deref(),
    );
    let (mut argv, session, choice) = if agent.trim().is_empty() {
        let l = command(
            site,
            &Ask {
                host: spec.host,
                scope: spec.scope,
                project: site.workspace(),
                prompt: spec.prompt,
                plan: false,
                model: &model,
                effort: &effort,
            },
        )?;
        (l.argv, l.session, l.choice)
    } else {
        let choice = launch_choice(spec.host, &model, &effort, &[]).map_err(Refused::NoCommand)?;
        let mut argv: Vec<String> = agent.split_whitespace().map(str::to_owned).collect();
        argv.push(spec.prompt.to_owned());
        insert(&mut argv, &choice.flags);
        (argv, String::new(), choice)
    };
    let choice = if spec.extra.is_empty() {
        choice
    } else {
        noted(spec.host, spec.extra, choice)
    };
    if !spec.extra.is_empty() {
        let prompt = argv.pop().unwrap_or_default();
        argv.extend(spec.extra.iter().cloned());
        argv.push(prompt);
    }
    Ok((argv, session, choice))
}

/// The clock-out gate's stall fingerprint as it stands at the launch: ticked boxes, the work
/// target's HEAD (or `artifact`), and the last checkpoint.
#[must_use]
pub fn progress_mark(site: &Site) -> String {
    let ticked = site
        .path("punch-list")
        .and_then(|p| fs::read_to_string(p).ok())
        .map_or(0, |t| nightshift_domain::punch::count_boxes(&t, 'x'));
    let mark = if crate::work_target::work_mode(site) == Some(crate::work_mode::WorkMode::Artifact)
    {
        "artifact".to_owned()
    } else {
        crate::work_target::work_target(site)
            .ok()
            .and_then(|t| {
                Command::new("git")
                    .arg("-C")
                    .arg(&t)
                    .args(["rev-parse", "HEAD"])
                    .stderr(Stdio::null())
                    .output()
                    .ok()
                    .filter(|o| o.status.success())
                    .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
            })
            .unwrap_or_else(|| "nohead".to_owned())
    };
    format!("{ticked}:{mark}:{}", checkpoint_token(site))
}

/// The id of the ledger's last checkpoint record, or `none`.
#[must_use]
pub fn checkpoint_token(site: &Site) -> String {
    crate::evidence_compare::ledger_path(site)
        .filter(|p| crate::state_dir::is_plain_file(p))
        .and_then(|p| fs::read_to_string(p).ok())
        .and_then(|t| {
            t.lines()
                .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
                .filter(|v| {
                    v.get("domain").and_then(serde_json::Value::as_str) == Some("checkpoint")
                })
                .filter_map(|v| {
                    v.get("id")
                        .map(|i| i.as_str().map_or_else(|| i.to_string(), str::to_owned))
                })
                .next_back()
        })
        .filter(|id| !id.is_empty())
        .unwrap_or_else(|| "none".to_owned())
}

/// Start `argv` detached in `dir`: its own session, no terminal, output appended to `out`.
fn detach(dir: &Path, out: &Path, argv: &[String]) -> std::io::Result<u32> {
    let log = fs::OpenOptions::new().create(true).append(true).open(out)?;
    let err = log.try_clone()?;
    let mut cmd = if crate::hosts::on_path("perl").is_some() {
        let mut c = Command::new("nohup");
        c.args([
            "perl",
            "-MPOSIX",
            "-e",
            "POSIX::setsid(); exec @ARGV or die \"exec: $!\\n\"",
        ]);
        c
    } else if crate::hosts::on_path("setsid").is_some() {
        let mut c = Command::new("nohup");
        c.arg("setsid");
        c
    } else {
        let mut c = Command::new("nohup");
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt as _;
            c.process_group(0);
        }
        c
    };
    cmd.args(argv)
        .current_dir(dir)
        .stdin(Stdio::null())
        .stdout(log)
        .stderr(err);
    Ok(cmd.spawn()?.id())
}

/// Start a headless worker on the site's run and return its pid. The lease is taken first and
/// the process attached to it, the run's worker-result names the host, its session and choice,
/// and the wrapper records how the worker ended.
///
/// # Errors
/// No command to run, the lease could not be taken, or the worker did not start.
pub fn start_background(site: &Site, spec: &Spec) -> Result<u32, Refused> {
    let (argv, session, choice) = argv(site, spec)?;
    crate::setup::ensure_work_target_link(site).map_err(|e| Refused::NotStarted(e.to_string()))?;
    let (generation, nonce) = lease::takeover(site, "", spec.host).map_err(|_| Refused::Lease)?;
    let mark = progress_mark(site);
    if let Some(dir) = spec.output.parent() {
        fs::create_dir_all(dir).map_err(|e| Refused::NotStarted(e.to_string()))?;
    }
    let result = site
        .path("worker-result")
        .ok_or_else(|| Refused::NotStarted("this layout keeps no worker result".to_owned()))?;
    if let Some(dir) = result.parent() {
        fs::create_dir_all(dir).map_err(|e| Refused::NotStarted(e.to_string()))?;
    }
    let mut record = format!("host={}\n", spec.host);
    if !session.is_empty() {
        put!(record, "session={session}\n");
    }
    if !choice.model.is_empty() {
        put!(record, "model={}\n", choice.model);
    }
    if !choice.effort.is_empty() {
        put!(record, "effort={}\n", choice.effort);
    }
    put!(
        record,
        "output={}\nstarted={}\n",
        spec.output.display(),
        clock::local_now(clock::Precision::Second)
    );
    fs::write(&result, record).map_err(|e| Refused::NotStarted(e.to_string()))?;
    if let Some(helper) = site
        .path("helper")
        .filter(|h| crate::state_dir::is_plain_file(h))
    {
        let mut text =
            fs::read_to_string(&helper).map_err(|e| Refused::NotStarted(e.to_string()))?;
        for (k, v) in [("model", &choice.model), ("effort", &choice.effort)] {
            if !v.is_empty() {
                put!(text, "{k}={v}\n");
            }
        }
        fs::write(&helper, text).map_err(|e| Refused::NotStarted(e.to_string()))?;
    }
    let run = site.selected_run().unwrap_or_default();
    // A POSIX trampoline holds a no-op trap, so a stop signal that reaches the whole process group
    // still leaves the worker's result to record; the worker itself gets the default handlers.
    let mut wrapped: Vec<String> = vec![
        "sh".to_owned(),
        "-c".to_owned(),
        WRAPPER.to_owned(),
        "ns-worker".to_owned(),
        spec.ns.display().to_string(),
        result.display().to_string(),
        "env".to_owned(),
        format!("{}={}", spec.project_env, site.workspace().display()),
        format!("NIGHTSHIFT_RUN={run}"),
        "NIGHTSHIFT_REVIVAL=1".to_owned(),
        format!("NIGHTSHIFT_LEASE_GENERATION={generation}"),
        format!("NIGHTSHIFT_LEASE_NONCE={nonce}"),
        format!("NIGHTSHIFT_WORKER_MARK={mark}"),
        format!("NIGHTSHIFT_WORKER_MODEL={}", choice.model),
        format!("NIGHTSHIFT_WORKER_EFFORT={}", choice.effort),
    ];
    wrapped.extend(argv);
    let pid =
        detach(spec.work, spec.output, &wrapped).map_err(|e| Refused::NotStarted(e.to_string()))?;
    let start = process::start_time(&pid.to_string());
    lease::attach_process(
        site,
        spec.host,
        &nonce,
        generation,
        &pid.to_string(),
        &start,
    )
    .map_err(|_| Refused::NotStarted("the lease no longer names this worker".to_owned()))?;
    Ok(pid)
}

/// The CLI's own output on one line, or "it printed nothing".
#[must_use]
pub fn cli_text(log: &Path) -> String {
    let text = crate::state_dir::is_plain_file(log)
        .then(|| fs::read_to_string(log).ok())
        .flatten()
        .unwrap_or_default();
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

/// The run's worker-result file, for the wrapper.
#[must_use]
pub fn result_path(site: &Site) -> Option<PathBuf> {
    site.path("worker-result")
}
