//! A custom agent the owner defines in the rules: its command line, its start and its end.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::path::Path;

use nightshift_domain::agent_line;

use super::endings::parent_log;
use crate::host::prompt::Prompt;
use crate::project::site::Site;
use crate::rules::rules_loader::Rules;
use crate::system::clock;
use crate::system::process;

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
        .filter(|r| crate::project::state_dir::is_plain_file(r))?;
    crate::rules::rules_loader::in_force(site)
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
        .filter(|r| crate::project::state_dir::is_plain_file(r))
        .ok_or("no rules file")?;
    let loaded = crate::rules::rules_loader::in_force(site);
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
    if crate::system::process::on_path(&bin).is_none() {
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
        || !crate::project::state_dir::is_plain_file(log)
    {
        return None;
    }
    let text = crate::record::record_files::shown(log);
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
    if let Some(binding) = crate::host::hosts::project_bindings().into_iter().next() {
        out.push((binding, site.workspace().display().to_string()));
    }
    let host = crate::host::hosts::env_host();
    if crate::host::hosts::known(&host) {
        out.push((crate::host::hosts::HOST_ENV.to_owned(), host));
    }
    let launchers = crate::installed::plugin::root()
        .map_or_default(|root| crate::installed::plugin::launcher_dirs(&root));
    if !launchers.is_empty() {
        let path = crate::system::env::var_os("PATH").unwrap_or_default();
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
    let marks = crate::host::hosts::conversation_marks();
    let unset: Vec<&str> = [
        "NIGHTSHIFT_REVIVAL",
        "NIGHTSHIFT_LEASE_GENERATION",
        "NIGHTSHIFT_LEASE_NONCE",
    ]
    .into_iter()
    .chain(marks.iter().map(String::as_str))
    .collect();
    let given = process::Given {
        env: &env,
        unset: &unset,
        input: None,
    };
    let made = process::supervised(&argv, given, &done);
    let pid = process::detach_supervised(&made, work, &out)?.id();
    let mut f = fs::OpenOptions::new().append(true).open(&result)?;
    std::io::Write::write_all(&mut f, format!("pid={pid}\n").as_bytes())?;
    Ok(pid)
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
        if let Err(e) = crate::host::usage::record(site, &reading) {
            eprintln!("ns: the custom agent's usage was not recorded: {e}");
        }
    }
    crate::crew::review_steps::over(
        site,
        rc != 0 || site.path("stop").is_some_and(|s| s.is_there()),
    );
    if rc != 0 {
        return;
    }
    if crate::shift::gate_usage::handback(site).is_err() {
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
