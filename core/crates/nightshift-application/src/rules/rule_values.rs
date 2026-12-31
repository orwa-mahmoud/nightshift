//! What the schema of the rules file cannot say of a setting's value: the value Nightshift works with
//! when no file states one, the folder its paths start from, and what else a new one has to be for
//! the code that reads it to use it.

use std::path::{Path, PathBuf};

use nightshift_domain::agent_identity::{connection_id_ok, SEAT_PARTS};
use nightshift_domain::ask::{Mode, OnTimeout};
use nightshift_domain::plan_warnings::ProjectSays;
use nightshift_domain::rule_schema::Rule;
use nightshift_domain::rules::AGENTS_BLOCK;
use nightshift_domain::secret_text;
use nightshift_domain::{gate, launch, loop_guard, resolve, shift_choices};
use serde_json::{json, Map, Value};

use crate::checkout::made_again;
use crate::checkout::work_target;
use crate::crew::cast;
use crate::crew::coordinator;
use crate::crew::worker;
use crate::filing::archive;
use crate::host::hosts;
use crate::planning::plan_room;
use crate::project::scaffold;
use crate::project::site::Site;
use crate::rules::elevation;
use crate::rules::history_rules;
use crate::rules::profile;
use crate::shift::idle;

/// The rules that hold an extended regular expression every command is matched with.
const PATTERNS: [&str; 3] = [
    "forbiddenCommands",
    "neverCommitPatterns",
    "planRoom.blockedCommands",
];
/// The setting that names what is copied into each new worktree.
const COPIED: &str = "shift.copyIn";
/// The setting that names the folder finished shifts are filed in.
const FILED: &str = "archive.root";

/// The folder a path the setting `name` holds starts from when it is not written in full: the
/// records folder for the archive, the top of the repository for the files a worktree gets, and the
/// project's folder for every other.
#[must_use]
pub fn path_base(site: &Site, name: &str) -> PathBuf {
    let project = site.workspace();
    let base = match name {
        FILED => site.state().root().to_path_buf(),
        // Until one repository is chosen, a file is named from the folder that holds them.
        COPIED => work_target::owner_work_target(site)
            .map_or_else(|_| project.to_path_buf(), |top| as_written(project, &top)),
        _ => project.to_path_buf(),
    };
    // Written as the system writes a path, so it opens the ones picked below it.
    base.components().collect()
}

/// `top`, a folder in full as the disk names it, by the path of `project` when it is that folder or
/// inside it, so both read alike where a link leads to the project.
fn as_written(project: &Path, top: &Path) -> PathBuf {
    crate::system::fs::resolved(project)
        .ok()
        .and_then(|real| Some(project.join(top.strip_prefix(real).ok()?)))
        .unwrap_or_else(|| top.to_path_buf())
}

/// The value of `rule` when no file states it, where one is known.
#[must_use]
pub fn built_in(rule: &Rule) -> Option<Value> {
    if rule.is_seat() {
        return Some(json!({ "host": "", "model": "", "effort": "" }));
    }
    let name = rule.name();
    // Of a category only the policy has a value there; its pattern is the guard's own.
    if name.starts_with("elevation.") && !name.ends_with(".policy") {
        return None;
    }
    resolve::builtin(&name).map_or_else(
        || of_its_reader(&name),
        |stated| serde_json::from_str(stated).ok(),
    )
}

/// The value Setup writes for `rule` where no code has one of its own, such as a message to the
/// agent: what reads it cannot work without it, so it goes back to this and is never taken out of
/// the project's rules.
#[must_use]
pub fn shipped(rule: &Rule) -> Option<Value> {
    if built_in(rule).is_some() {
        return None;
    }
    let template: Map<String, Value> = serde_json::from_str(scaffold::RULES_TEMPLATE).ok()?;
    rule.of(&template)
}

/// What the code that reads `name` works with when no file states it.
fn of_its_reader(name: &str) -> Option<Value> {
    Some(match name {
        "askOwner.enabled"
        | "baselineGates"
        | "receiptsAutoCommit"
        | "signing.warn"
        | "signing.confirmedOnly" => false.into(),
        "askOwner.mode" => Mode::default().word().into(),
        "askOwner.onTimeout" => OnTimeout::default().word().into(),
        "askOwner.waitMinutes" => shift_choices::DEFAULT_WAIT_MINUTES.into(),
        "agents.cooldownMinutes" => launch::DEFAULT_COOLDOWN_MINUTES.into(),
        "agents.coordinator.waitMinutes" => coordinator::WAIT_DEFAULT.into(),
        "agents.custom" => json!({}),
        "agents.fallbackAfter" => launch::DEFAULT_FALLBACK_AFTER.into(),
        "recovery.tellAfterDeaths" => nightshift_domain::outage::DEFAULT_TELL_AFTER_DEATHS.into(),
        "clockOutReminderLimit" => gate::DEFAULT_REMINDER_LIMIT.into(),
        "clockOutReminderMode" => "full".into(),
        "edgeCases.packsPaths"
        | "gates.stacksPaths"
        | "planRoom.blockedTools"
        | "receipts.evidence.kindsPaths"
        | "recovery.cursorFlags"
        | "retention.exclude"
        | "retention.pin"
        | "retention.policies"
        | "signing.require"
        | made_again::SETTING => json!([]),
        "idleWindowMinutes" => idle::WINDOW_DEFAULT.into(),
        "longUnitWarnMinutes"
        | "retention.archiveDays"
        | "retention.runtimeLogDays"
        | "stallWarnEvery" => 0.into(),
        "disk.keepNotTaken" => false.into(),
        "disk.alertAt" => nightshift_domain::disk::DEFAULT_ALERT_AT.into(),
        "disk.warnAt" => nightshift_domain::disk::DEFAULT_WARN_AT.into(),
        "loopGuard.stopAt" => loop_guard::DEFAULT_STOP_AT.into(),
        "loopGuard.warnAt" => loop_guard::DEFAULT_WARN_AT.into(),
        "notifyCommand" | "receipts.evidence.kindTemplatePath" | "watchAgent" => "".into(),
        "planWarnings.noGates" | "planWarnings.noEvidence" => ProjectSays::default().word().into(),
        "planRoom.blockedCommands" => plan_room::BLOCKED_COMMANDS_DEFAULT.into(),
        "schedule.accessNote" => {
            hosts::field(hosts::schedule_host()?, "SCHEDULE_ACCESS_NOTE")?.into()
        }
        "schedule.codexAccess" => "project".into(),
        "shifts.layout" => nightshift_domain::archive::DEFAULT_FOLDER_LAYOUT.into(),
        "conversations.recordDecisions" | "watchAfterUsageLimit" => true.into(),
        "watchLimitMaxWaitHours" => coordinator::MAX_WAIT_HOURS_DEFAULT.into(),
        _ => return None,
    })
}

/// What keeps the code that reads `rule` from working with `value`, a value the schema takes.
///
/// # Errors
/// What is wrong with it and what it can be, in words a person reads.
pub fn usable(site: &Site, rule: &Rule, value: &Value) -> Result<(), String> {
    let name = rule.name();
    if rule.is_seat() {
        return seat(site, &name, value);
    }
    let parts: Vec<&str> = rule.path.iter().map(String::as_str).collect();
    match (parts.as_slice(), value) {
        (["plan", "profile"], Value::String(key)) if !key.trim().is_empty() => {
            profile::read(site, key.trim()).map(|_| ())
        }
        ([AGENTS_BLOCK, _, "fallback"], Value::Array(all)) => all
            .iter()
            .enumerate()
            .try_for_each(|(i, one)| stands_by(site, &format!("entry {} of {name}", i + 1), one)),
        ([AGENTS_BLOCK, seat, "host"], Value::String(host)) => worker_known(site, seat, host),
        ([AGENTS_BLOCK, _, part @ ("model" | "effort")], Value::String(word)) => {
            word_ok(&name, part, word)
        }
        ([AGENTS_BLOCK, "custom"], Value::Object(all)) => all
            .iter()
            .try_for_each(|(agent, one)| custom(&format!("{name}.{agent}"), one.get("command"))),
        ([AGENTS_BLOCK, "custom", _], one) => custom(&name, one.get("command")),
        ([AGENTS_BLOCK, "custom", agent, "command"], one) => {
            custom(&format!("{AGENTS_BLOCK}.custom.{agent}"), Some(one))
        }
        (_, Value::String(folder)) if name == FILED => {
            archive::root_named(site, folder).map(|_| ())
        }
        (_, Value::String(file)) if name == history_rules::SETTING && !file.trim().is_empty() => {
            history_rules::can_name(site, file)
        }
        (_, Value::Array(all)) if name == COPIED => all
            .iter()
            .enumerate()
            .filter_map(|(i, one)| Some((i, one.as_str()?)))
            .try_for_each(|(i, one)| inside(&format!("entry {} of {name}", i + 1), one)),
        (_, Value::Array(all)) if name == made_again::SETTING => all
            .iter()
            .enumerate()
            .filter_map(|(i, one)| Some((i, one.as_str()?)))
            .try_for_each(|(i, one)| {
                made_again::usable(&format!("entry {} of {name}", i + 1), one)
            }),
        (_, Value::String(text)) => pattern(&name, text),
        _ => Ok(()),
    }
}

/// A pattern the guards match commands with must be one `grep -E` takes. A pattern that takes
/// secrets out of shared records must be one the finder can read.
fn pattern(name: &str, text: &str) -> Result<(), String> {
    if name == secret_text::ALSO || name == secret_text::NEVER {
        return secret_text::pattern_ok(text).map_err(|why| format!("{name} {why}"));
    }
    let matched =
        PATTERNS.contains(&name) || (name.starts_with("elevation.") && name.ends_with(".pattern"));
    if !matched || text.is_empty() || elevation::matches(text, &[]).is_some() {
        return Ok(());
    }
    Err(elevation::unchecked().unwrap_or_else(|| {
        format!(
            "{name} is not a valid extended regular expression, so the guard it configures could not run"
        )
    }))
}

/// One part of a seat; empty for one it leaves out.
fn part<'v>(seat: &'v Value, key: &str) -> &'v str {
    seat.get(key).and_then(Value::as_str).unwrap_or_default()
}

/// The agent `host` can take the place `role` names: a host Nightshift knows, or for a Builder and a
/// Reviewer an agent of the person's own. The watchman brings a Coordinator back, which it can do for
/// a host alone.
fn worker_known(site: &Site, role: &str, host: &str) -> Result<(), String> {
    if host.is_empty() {
        return Ok(());
    }
    cast::cannot_be(site, role, host).map_or(Ok(()), Err)
}

/// The model or the effort `word` is a name a host takes.
fn word_ok(name: &str, part: &str, word: &str) -> Result<(), String> {
    if word.is_empty() || hosts::worker_name_ok(word) {
        return Ok(());
    }
    Err(format!(
        "{word} is not a name an agent takes for its {part} ({name}): use letters, digits and . _ : + -"
    ))
}

/// The model and the effort of `seat` are names its agent can be given, and the effort has its model.
fn choices(name: &str, seat: &Value) -> Result<(), String> {
    let [host, connection, model, effort] = SEAT_PARTS.map(|key| part(seat, key));
    if let Some(why) = cast::takes_no_model(host, model, effort) {
        return Err(format!("{why} ({name})"));
    }
    if !connection.is_empty() && !connection_id_ok(connection) {
        return Err(format!(
            "{connection} is not the name of a connection ({name}): use lower-case letters, digits, - _ and ."
        ));
    }
    word_ok(name, "model", model)?;
    word_ok(name, "effort", effort)?;
    if !effort.is_empty() && model.is_empty() {
        return Err(format!(
            "{name} names an effort and no model; name the model too, or leave the effort out"
        ));
    }
    Ok(())
}

/// What keeps the agents of the role `name` leads to, such as `agents.builder`, from working on
/// `value`, its host, model and effort.
///
/// # Errors
/// As [`usable`].
pub fn seat(site: &Site, name: &str, value: &Value) -> Result<(), String> {
    let role = name.rsplit('.').next().unwrap_or(name);
    worker_known(site, role, part(value, "host"))?;
    choices(name, value)
}

/// An agent that takes over from another.
fn stands_by(site: &Site, at: &str, one: &Value) -> Result<(), String> {
    let host = part(one, "host");
    if host.is_empty() {
        return Err(format!("{at} names no agent"));
    }
    let role = at.split('.').nth(1).unwrap_or_default();
    worker_known(site, role, host).map_err(|why| format!("{at}: {why}"))?;
    choices(at, one)
}

/// The command of the agent `name`, which a person added.
fn custom(name: &str, command: Option<&Value>) -> Result<(), String> {
    command
        .and_then(Value::as_str)
        .and_then(worker::template_problem)
        .map_or(Ok(()), |why| {
            Err(format!(
                "{name}.command {why}; it is written as: program {{prompt}} {{workdir}}, with the program's own options where they belong"
            ))
        })
}

/// A path copied into a worktree stays inside it.
fn inside(at: &str, path: &str) -> Result<(), String> {
    let path = path.replace('\\', "/");
    let out =
        nightshift_domain::path_text::is_absolute(&path) || path.split('/').any(|p| p == "..");
    if out {
        return Err(format!(
            "{at}, {path}, is outside the repository; name a file by its path from the repository's top"
        ));
    }
    Ok(())
}
