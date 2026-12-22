//! One rule changed at the owner's request, for one shift or for the whole project, armed shifts
//! included.
//!
//! A shift keeps a rule of its own in the rules file of its folder, which answers before the
//! shared one for that shift and its agents alone. Every guard reads the rules at each call, so a
//! change holds from the next call on. What an armed shift froze into its policy is brought in
//! step in the same change; when that fails, the rules file goes back to what it was.

use std::fs;
use std::path::{Path, PathBuf};

use nightshift_domain::fits::{alike, RULE};
use nightshift_domain::layout;
use nightshift_domain::owner_request::BUILT_IN;
use nightshift_domain::resolve;
use nightshift_domain::rule_schema::{self, Rule};
use serde_json::{Map, Value};

use crate::decisions::ParkNotice;
use crate::lock::PidLock;
use crate::offered_models::{self, Standing};
use crate::rules_loader::{self, load, Strictness};
use crate::site::Site;
use crate::{cast, catalog, elevation, policy_write, profile, shift_log, write};

/// How often the site lock is tried, a fifth of a second apart.
const LOCK_TRIES: u32 = 50;
/// The schema the plugin ships for the rules file.
const SCHEMA: &str =
    include_str!("../../../../plugins/nightshift/config/nightshift-rules.schema.json");
/// The rules that hold an extended regular expression every command is matched with.
const PATTERNS: [&str; 2] = ["forbiddenCommands", "neverCommitPatterns"];
/// The rules a session's own variable answers before the rules file does.
const SESSION_OVERRIDES: [(&str, &str); 5] = [
    ("forbiddenCommands", "NIGHTSHIFT_FORBIDDEN_COMMANDS"),
    ("protectedDirs", "NIGHTSHIFT_PROTECTED_DIRS"),
    ("expectedEmail", "NIGHTSHIFT_EXPECTED_EMAIL"),
    ("neverCommitPatterns", "NIGHTSHIFT_NEVER_COMMIT_PATTERNS"),
    ("toolDeny", "NIGHTSHIFT_TOOL_RULES"),
];

/// Where a change holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    /// The shift of the site and its agents, until it is filed.
    Shift,
    /// The project: every shift that has no value of its own, now and later.
    Project,
}

/// A change that was made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Changed {
    pub rule: String,
    /// The values before and after as JSON; `None` where no file states one.
    pub old: Option<Value>,
    pub new: Option<Value>,
    /// The rule already had this value.
    pub same: bool,
    /// What still keeps the change from holding somewhere, one sentence each.
    pub notes: Vec<String>,
}

/// A value as a message and the log name it.
#[must_use]
pub fn shown(value: Option<&Value>) -> String {
    value.map_or_else(|| BUILT_IN.to_owned(), Value::to_string)
}

/// The value of `rule` when no file states it, where the settings name one.
#[must_use]
pub fn built_in(rule: &Rule) -> Option<Value> {
    let name = rule.name();
    // Of a category only the policy has a value there; its pattern is the guard's own.
    if name.starts_with("elevation.") && !name.ends_with(".policy") {
        return None;
    }
    serde_json::from_str(resolve::builtin(&name)?).ok()
}

/// The shift an agent of one of its items works for, or the site itself.
#[must_use]
pub fn of_shift(site: &Site) -> Site {
    site.parent_shift()
        .map_or_else(|| site.clone(), |shift| site.for_shift(&shift))
}

/// Every armed shift of the project.
#[must_use]
pub fn live_shifts(site: &Site) -> Vec<Site> {
    if !site.keeps_shifts() {
        return Some(site.clone())
            .filter(Site::is_live)
            .into_iter()
            .collect();
    }
    layout::shifts(site.state())
        .iter()
        .map(|name| site.for_shift(name))
        .filter(|s| s.parent_shift().is_none() && s.is_live())
        .collect()
}

/// What the rules file at `file` holds.
///
/// # Errors
/// It cannot be read, or is no JSON object.
pub fn document(file: &Path) -> Result<Map<String, Value>, String> {
    let text =
        fs::read_to_string(file).map_err(|e| format!("{} cannot be read: {e}", file.display()))?;
    serde_json::from_str(&text).map_err(|e| format!("{} cannot be read: {e}", file.display()))
}

/// What the rules in force for `site` state for `rule`, from the narrowest file that states it.
fn stated(site: &Site, rule: &Rule) -> Result<Option<Value>, String> {
    stated_beside(site, rule, None)
}

/// As [`stated`], with the rules file `without` left out.
fn stated_beside(
    site: &Site,
    rule: &Rule,
    without: Option<&Path>,
) -> Result<Option<Value>, String> {
    for file in rules_loader::layers(site)? {
        if without == Some(file.as_path()) {
            continue;
        }
        if let Some(value) = rule.of(&document(&file)?) {
            return Ok(Some(value.clone()));
        }
    }
    Ok(None)
}

/// Which rules file states a rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatedBy {
    /// The shift's own.
    Shift,
    /// The project's.
    Project,
    /// None does, so the built-in value answers.
    Nobody,
}

/// Who states the rule `name` for the site's shift.
///
/// # Errors
/// It is no rule, or a rules file cannot be read.
pub fn stated_by(site: &Site, name: &str) -> Result<StatedBy, String> {
    let schema = schema()?;
    let rule = rule_schema::find(&schema, name).ok_or_else(|| format!("{name} is not a rule"))?;
    let own = rules_loader::shift_file_path(site);
    for file in rules_loader::layers(site)? {
        if rule.of(&document(&file)?).is_some() {
            return Ok(if own.as_ref() == Some(&file) {
                StatedBy::Shift
            } else {
                StatedBy::Project
            });
        }
    }
    Ok(StatedBy::Nobody)
}

/// Whether the guards can run with `value`: a pattern must be one `grep -E` takes.
fn usable(rule: &Rule, value: Option<&Value>) -> Result<(), String> {
    let name = rule.name();
    let pattern = PATTERNS.contains(&name.as_str())
        || (name.starts_with("elevation.") && name.ends_with(".pattern"));
    match value.and_then(Value::as_str).filter(|_| pattern) {
        Some(text) if !text.is_empty() && elevation::matches(text, &[]).is_none() => Err(elevation::unchecked().unwrap_or_else(|| format!(
            "{name} is not a valid extended regular expression, so the guard it configures could not run"
        ))),
        _ => Ok(()),
    }
}

/// Whether what `value` names for `rule` is there: the agents of a role, or the project's profile.
///
/// # Errors
/// It is not, and the ones there are.
pub(crate) fn named(site: &Site, rule: &Rule, value: &Value) -> Result<(), String> {
    match keys(rule).as_slice() {
        ["agents", "coordinator" | "builder" | "reviewer", "host"] => agent(site, value),
        ["agents", "coordinator" | "builder" | "reviewer", "fallback"] => value
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|one| one.get("host"))
            .try_for_each(|host| agent(site, host)),
        ["plan", "profile"] => a_profile(site, value.as_str().unwrap_or_default().trim()),
        _ => Ok(()),
    }
}

fn keys<'r>(rule: &'r Rule) -> Vec<&'r str> {
    rule.path.iter().map(String::as_str).collect()
}

/// Whether `said`, an agent as `host` or `host/connection`, is one of the project; no agent is
/// none to check.
fn agent(site: &Site, said: &Value) -> Result<(), String> {
    let host = said.as_str().and_then(|said| said.split('/').next());
    host.filter(|host| !host.is_empty())
        .and_then(|host| cast::no_agent(site, host))
        .map_or(Ok(()), Err)
}

/// Whether the profiles catalog holds `key`; without a catalog to read there is nothing to check it
/// against.
fn a_profile(site: &Site, key: &str) -> Result<(), String> {
    if key.is_empty() || catalog::entry_in_force(site, profile::PROFILES, key).is_some() {
        return Ok(());
    }
    let held = profile::keys(site);
    if held.is_empty() {
        return Ok(());
    }
    Err(catalog::none_named(profile::PROFILES, key, held))
}

/// The rules file a change of `scope` is written to.
fn target(site: &Site, scope: Scope) -> Result<PathBuf, String> {
    match scope {
        Scope::Shift => rules_loader::shift_file_path(site).ok_or_else(|| {
            "no shift is named to keep a rule of its own; name one, or change the rule for the project".to_owned()
        }),
        Scope::Project => site
            .path("rules")
            .filter(|f| f.is_file())
            .ok_or_else(|| "this project has no rules file; run Setup first".to_owned()),
    }
}

/// The rules schema the plugin ships.
///
/// # Errors
/// It cannot be read.
pub fn schema() -> Result<Value, String> {
    serde_json::from_str(SCHEMA).map_err(|e| format!("the rules schema cannot be read: {e}"))
}

/// The rule `name` and the value `text` gives it, checked for a change of `scope`.
fn wanted<'a>(
    site: &Site,
    schema: &'a Value,
    name: &str,
    text: Option<&str>,
    scope: Scope,
) -> Result<(Rule<'a>, Option<Value>), String> {
    let rule = rule_schema::find(schema, name).ok_or_else(|| {
        let all = rule_schema::leaves(schema, &[]);
        let names: Vec<&str> = all.iter().map(|leaf| leaf.name.as_str()).collect();
        RULE.refusal(name, alike(name, &names, '.'))
    })?;
    if scope == Scope::Shift && name == "shift.hours" {
        return Err("shift.hours is the length new shifts start with; move this shift's deadline with ns extend".to_owned());
    }
    let new = text.map(|text| rule.read(text)).transpose()?;
    usable(&rule, new.as_ref())?;
    if let Some(value) = &new {
        named(site, &rule, value)?;
    }
    Ok((rule, new))
}

/// What a change of a rule would do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Preview {
    pub old: Option<Value>,
    /// The value that would hold where the change reaches: without one of its own a shift follows
    /// the project, and what no file states is built in. `None` when no name is known for that.
    pub then: Option<Value>,
    /// The rule already has this value where the change would put it.
    pub same: bool,
    /// The value in force would stay what it is, in every armed shift the change reaches.
    pub holds: bool,
}

/// What [`change`] would do, without doing it.
///
/// # Errors
/// Why it cannot be done.
pub fn preview(
    site: &Site,
    name: &str,
    value: Option<&str>,
    scope: Scope,
) -> Result<Preview, String> {
    let site = &of_shift(site);
    let schema = schema()?;
    let (rule, new) = wanted(site, &schema, name, value, scope)?;
    let file = target(site, scope)?;
    let was = if file.is_file() {
        rule.of(&document(&file)?).cloned()
    } else {
        None
    };
    let same = was == new;
    let old = match scope {
        Scope::Shift => stated(site, &rule)?,
        Scope::Project => was,
    };
    let then = match (new, scope) {
        (None, Scope::Shift) => stated_beside(site, &rule, Some(&file))?,
        (new, _) => new,
    }
    .or_else(|| built_in(&rule));
    let mut holds = then.is_some() && then == old.clone().or_else(|| built_in(&rule));
    for shift in reached(site, scope) {
        holds = holds && policy_write::follows(&shift, &rule)?;
    }
    Ok(Preview {
        old,
        then,
        same,
        holds,
    })
}

/// The armed shifts, or the one named, that a change of `scope` holds for.
fn reached(site: &Site, scope: Scope) -> Vec<Site> {
    match scope {
        Scope::Shift => vec![site.clone()],
        Scope::Project => live_shifts(site),
    }
}

/// Put `text` at `file`, or with `None` remove it.
fn put_back(file: &Path, text: Option<&str>) -> std::io::Result<()> {
    match text {
        Some(text) => write::replace(file, text),
        None => write::drop_path(file),
    }
}

/// Set the rule `name` to `value`, or with `None` take its value out of the file so the next one
/// answers. `said` is how the owner asked, for the log of each armed shift the change reaches.
///
/// # Errors
/// Why nothing was changed.
pub fn change(
    site: &Site,
    name: &str,
    value: Option<&str>,
    scope: Scope,
    said: &str,
) -> Result<Changed, String> {
    let site = &of_shift(site);
    let schema = schema()?;
    let (rule, new) = wanted(site, &schema, name, value, scope)?;
    let file = target(site, scope)?;
    let _held = site
        .path("lock")
        .and_then(|l| PidLock::acquire(&l, LOCK_TRIES))
        .ok_or("another Nightshift command holds this project's lock; wait a moment, then run this again")?;
    let old = stated(site, &rule)?;
    let before = match fs::read_to_string(&file) {
        Ok(text) => Some(text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(format!("{} cannot be read: {e}", file.display())),
    };
    let mut doc = match &before {
        Some(_) => document(&file)?,
        None => Map::new(),
    };
    let was = rule.of(&doc).cloned();
    rule.put(&mut doc, new.as_ref())?;
    let next = nightshift_domain::json::pretty(&Value::Object(doc)) + "\n";
    nightshift_domain::rules::scan(&next).map_err(|e| format!("the rules would not load: {e}"))?;
    let reached = reached(site, scope);
    if was != new {
        if let Some(dir) = file.parent() {
            fs::create_dir_all(dir).map_err(|e| format!("{} was not made: {e}", dir.display()))?;
        }
        write::replace(&file, &next)
            .map_err(|e| format!("{} could not be written: {e}", file.display()))?;
    }
    if let Err(why) = follow(&reached, &rule) {
        return Err(undo(&file, before.as_deref(), &reached, &rule, &why));
    }
    let now = stated(site, &rule)?;
    let same = was == new;
    let mut notes = notes(&rule, new.as_ref(), scope, &reached);
    notes.extend(unlisted_model(site, &schema, &rule, new.as_ref())?);
    if !same {
        let held = match scope {
            Scope::Shift => "this shift",
            Scope::Project => "the project",
        };
        let line = format!(
            "rule changed at the owner's request: {} {} → {} for {held}; {said}",
            rule.name(),
            shown(if scope == Scope::Shift {
                old.as_ref()
            } else {
                was.as_ref()
            }),
            shown(new.as_ref())
        );
        for shift in &reached {
            shift_log::note(shift, &line);
        }
    }
    Ok(Changed {
        notes,
        rule: rule.name(),
        old,
        new: now,
        same,
    })
}

/// Bring the policy of every shift in `reached` in step with the rules, once they read strictly.
fn follow(reached: &[Site], rule: &Rule) -> Result<(), String> {
    for shift in reached {
        load(shift, Strictness::Strict, &ParkNotice)?;
        policy_write::follow_rule(shift, rule)?;
    }
    Ok(())
}

/// Put the rules file back after `why`, and say what came of it.
fn undo(file: &Path, before: Option<&str>, reached: &[Site], rule: &Rule, why: &str) -> String {
    if let Err(e) = put_back(file, before) {
        return format!(
            "{why}; the change stands in {}, which could not be put back: {e}. Run the same command again to finish it",
            file.display()
        );
    }
    match follow(reached, rule) {
        Ok(()) => format!("{why}; nothing was changed"),
        // The policy that failed still holds what it did before the change.
        Err(_) => format!("{why}; {} is as it was", file.display()),
    }
}

/// That the agent of a role did not list the model `rule` gives it when it was last asked: the
/// model is kept, and the agent decides whether it runs.
fn unlisted_model(
    site: &Site,
    schema: &Value,
    rule: &Rule,
    new: Option<&Value>,
) -> Result<Option<String>, String> {
    let ["agents", role, "model"] = keys(rule)[..] else {
        return Ok(None);
    };
    let Some(host) = rule_schema::find(schema, &format!("agents.{role}.host")) else {
        return Ok(None);
    };
    let host = stated(site, &host)?;
    let text = |value: Option<&Value>| value.and_then(Value::as_str).map_or_default(str::to_owned);
    let (host, model) = (text(host.as_ref()), text(new));
    if host.is_empty() || model.is_empty() {
        return Ok(None);
    }
    Ok(match offered_models::standing(&host, &model, "") {
        Ok(Standing::Unlisted(why)) | Err(why) => Some(why),
        Ok(Standing::Listed | Standing::NoEffort(_)) => None,
    })
}

/// What still answers before the value just written: a shift's own rule under a project's, and a
/// variable this session sets.
fn notes(rule: &Rule, new: Option<&Value>, scope: Scope, reached: &[Site]) -> Vec<String> {
    let mut out = Vec::new();
    if scope == Scope::Project {
        for shift in reached {
            let holds = stated(shift, rule).ok().flatten();
            if holds.as_ref() != new {
                out.push(format!(
                    "the armed shift {} keeps a value of its own, {}; change it there with --scope shift",
                    shift.selected_shift().unwrap_or_default(),
                    shown(holds.as_ref())
                ));
            }
        }
    }
    let first = rule.path.first().map(String::as_str);
    for (_, variable) in SESSION_OVERRIDES.iter().filter(|(r, _)| first == Some(*r)) {
        if std::env::var_os(variable).is_some_and(|v| !v.is_empty()) {
            out.push(format!("{variable} is set in this session and answers before the rules file; a session started without it follows the rule"));
        }
    }
    out
}
