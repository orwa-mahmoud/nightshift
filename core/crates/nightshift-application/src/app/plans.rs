//! A project's waiting plans: listed, made, copied, renamed and deleted. Its decisions, the role defaults, who
//! works an item, how a plan starts and the project's settings each have a file of their own.

mod assigning;
mod decisions;
mod defaults;
mod project_settings;
mod starting;

use std::path::Path;

use crate::project::workspace::records_folder;
use crate::shift::punch_file;
use crate::system::clock;
use nightshift_domain::layout::LAYOUT_VERSION;
use nightshift_domain::plan_records::{self as records, Decision, Plan};
use serde_json::{json, Map, Value};

use super::plugin::NoCopy;
use super::records::{layout, list_text, text, RecordError};
use super::verbs::VerbError;
use super::{plan_edits, verbs};

pub use assigning::{assign, assign_ids};
pub(super) use assigning::{assignment, role_lines};
pub use decisions::{all_decisions, answer, decisions, label, recorded_decisions};
pub(super) use decisions::{ANSWERS, DECISIONS_DIR, FOLLOW_UP};
pub use defaults::{agent_defaults, set_agent_defaults, templates, AgentDefaults};
pub(crate) use project_settings::IN_THE_APP;
pub use project_settings::{
    ask_owner, note_clicks, permissions, settings, settings_as, worktrees, AskSetting,
};
pub use starting::{repositories, start_options, NamedProfile, StartOptions};

/// Why a plans operation did not answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlansError {
    /// No such plan or decision.
    NotFound,
    /// The request cannot be done as asked.
    Invalid,
    /// No copy of the plugin can do it.
    NoCopy(NoCopy),
    /// The plugin's verb refused, with its reason when it gave one a person can read.
    Refused(Option<String>),
    /// The decision already has an answer from someone else; it is carried, as it now stands.
    Answered(Box<Decision>),
    /// The part of the plan changed since it was read; it is carried, as it now reads.
    Changed(String),
    /// The plan could not be written, and stands as it did: why, for the log.
    NotSaved(String),
    /// The records cannot be read; the message names the file.
    Unreadable(String),
}

impl From<RecordError> for PlansError {
    fn from(e: RecordError) -> Self {
        match e {
            RecordError::NotFound => Self::NotFound,
            RecordError::Unreadable(why) => Self::Unreadable(why),
        }
    }
}

impl From<VerbError> for PlansError {
    fn from(e: VerbError) -> Self {
        match e {
            VerbError::NoCopy(why) => Self::NoCopy(why),
            VerbError::Refused { stderr, .. } => Self::Refused(verbs::reason(&stderr)),
        }
    }
}

fn folder(project: &Path, key: &str) -> Result<std::path::PathBuf, PlansError> {
    let table = layout()?;
    let rel = table
        .path_at(LAYOUT_VERSION, key)
        .ok_or_else(|| PlansError::Unreadable(format!("the layout keeps no {key}")))?;
    Ok(records_folder(project).join(rel))
}

pub(super) fn site(project: &Path) -> Result<crate::project::site::Site, PlansError> {
    crate::project::site::Site::open(project, None)
        .map(|site| site.of_project())
        .map_err(|e| PlansError::Unreadable(format!("the layout table: {e:?}")))
}

/// The plan document of the waiting plan `key`.
///
/// # Errors
/// No such plan, or the layout keeps no plan folders.
fn list_file(project: &Path, key: &str) -> Result<std::path::PathBuf, PlansError> {
    let site = site(project)?;
    if crate::planning::plans::root(&site).is_none() {
        return Err(PlansError::Unreadable(
            "the layout keeps no plan folders".to_owned(),
        ));
    }
    crate::planning::plans::list_of(&site, key).ok_or(PlansError::NotFound)
}

/// Where the plan `key` is kept, relative to the project.
///
/// # Errors
/// No such plan, or the layout keeps no plans.
pub fn plan_path(project: &Path, key: &str) -> Result<String, PlansError> {
    Ok(super::records::relative(project, &list_file(project, key)?))
}

/// The file of each item of the plan `key` that `ids` name, relative to the project; `None` where the
/// item has no file of its own.
///
/// # Errors
/// No such plan, or the layout keeps no plans.
pub fn item_paths(
    project: &Path,
    key: &str,
    ids: &[Option<String>],
) -> Result<Vec<Option<String>>, PlansError> {
    let files = punch_file::item_files(&list_file(project, key)?);
    Ok(ids
        .iter()
        .map(|id| punch_file::file_of(&files, id.as_deref()?))
        .map(|file| file.map(|file| super::records::relative(project, file)))
        .collect())
}

/// Every waiting plan, by key, each with its record.
///
/// # Errors
/// The plan files cannot be read.
pub fn plans(project: &Path) -> Result<Vec<Plan>, PlansError> {
    let site = site(project)?;
    let mut out = Vec::new();
    for w in crate::planning::plans::waiting(&site) {
        let Some(markdown) = list_text(&w.list(&site))? else {
            continue;
        };
        let own = crate::planning::plans::path_in(&site, "plan-history", &w.key);
        let record = match own {
            Some(file) => text(&file)?,
            None => None,
        };
        let record = match (
            record,
            crate::planning::plan_record::staged_file(&site, &w.key),
        ) {
            (Some(r), _) => Some(r),
            (None, Some(staged)) => text(&staged)?,
            (None, None) => None,
        };
        out.push(Plan {
            created: w.created(&site).and_then(clock::utc_moment_at),
            updated: w.updated().and_then(clock::utc_moment_at),
            ..records::plan(&w.key, &markdown, record)
        });
    }
    out.sort_by(|a, b| a.key.cmp(&b.key));
    Ok(out)
}

/// The plan `key`.
///
/// # Errors
/// No such plan, or the plan files cannot be read.
pub fn plan(project: &Path, key: &str) -> Result<Plan, PlansError> {
    plans(project)?
        .into_iter()
        .find(|p| p.key == key)
        .ok_or(PlansError::NotFound)
}

/// The profile `folder` named, as the plan page and the shift page read it; null when it named
/// none. A copy that cannot be read is said on stderr, and the page still opens.
#[must_use]
pub fn profile_json(project: &Path, folder: &Path) -> Value {
    let Ok(site) = site(project) else {
        return Value::Null;
    };
    match crate::rules::profile::held_named(&site, folder) {
        Ok(Some(held)) => held.json(),
        Ok(None) => Value::Null,
        Err(why) => {
            eprintln!("ns ui: the profile could not be read: {why}");
            Value::Null
        }
    }
}

/// Whether the catalog profile has changed since the waiting plan `key` took its copy.
#[must_use]
pub fn profile_changed(project: &Path, key: &str) -> bool {
    let Ok(site) = site(project) else {
        return false;
    };
    let Some(plan) = crate::planning::plans::find(&site, key) else {
        return false;
    };
    crate::rules::profile_review::profile_changed(&site, &plan.dir)
}

/// The profile the waiting plan `key` holds.
///
/// # Errors
/// No such plan.
pub fn held_profile(project: &Path, key: &str) -> Result<Value, PlansError> {
    let site = site(project)?;
    let plan = crate::planning::plans::find(&site, key).ok_or(PlansError::NotFound)?;
    Ok(profile_json(project, &plan.dir))
}

/// Changes the waiting plan `key`'s profile: `{ "profile": KEY }` copies that catalog entry,
/// `{ "profile": null }` follows the project again, `{ "facts": [...] }` changes the copy.
///
/// # Errors
/// No such plan, the request is not one, or the change was refused.
pub fn change_held_profile(project: &Path, key: &str, body: &Value) -> Result<Value, PlansError> {
    let site = site(project)?;
    let plan = crate::planning::plans::find(&site, key).ok_or(PlansError::NotFound)?;
    let fields = object(body, &["profile", "facts"])?;
    match (fields.get("profile"), fields.get("facts")) {
        (Some(profile), None) => {
            let chosen = match profile {
                Value::Null => None,
                Value::String(name) if !name.trim().is_empty() => Some(name.trim()),
                _ => return Err(PlansError::Invalid),
            };
            crate::planning::plan_choice::choose_profile(&site, key, chosen)
                .map_err(|why| PlansError::Refused(Some(why)))?;
        }
        (None, Some(facts)) => {
            let given = facts_of(facts)?;
            crate::rules::profile::set_held(&plan.dir, &given)
                .map_err(|why| PlansError::Refused(Some(why)))?;
        }
        _ => return Err(PlansError::Invalid),
    }
    held_profile(project, key)
}

/// The facts a form gives, each a name and a value.
fn facts_of(facts: &Value) -> Result<Vec<(String, String)>, PlansError> {
    let rows = facts.as_array().ok_or(PlansError::Invalid)?;
    rows.iter()
        .map(|row| {
            let name = row
                .get("name")
                .and_then(Value::as_str)
                .filter(|n| !n.trim().is_empty())
                .ok_or(PlansError::Invalid)?;
            let value = row
                .get("value")
                .and_then(Value::as_str)
                .ok_or(PlansError::Invalid)?;
            Ok((name.to_owned(), value.to_owned()))
        })
        .collect()
}

pub(super) fn object<'a>(
    body: &'a Value,
    allowed: &[&str],
) -> Result<&'a Map<String, Value>, PlansError> {
    let fields = body.as_object().ok_or(PlansError::Invalid)?;
    if fields.keys().any(|k| !allowed.contains(&k.as_str())) {
        return Err(PlansError::Invalid);
    }
    Ok(fields)
}

/// One line of text, no line break in it.
pub(super) fn line(v: &Value) -> Result<String, PlansError> {
    match v {
        Value::String(s) if !s.contains(['\n', '\r']) => Ok(s.clone()),
        _ => Err(PlansError::Invalid),
    }
}

fn run(project: &Path, args: &[String]) -> Result<(), PlansError> {
    verbs::run_accepted(project, args, &[], |c| c == 0)?;
    Ok(())
}

pub(super) fn base(verb: &str, project: &Path) -> Vec<String> {
    vec![
        verb.to_owned(),
        "--project".to_owned(),
        project.to_string_lossy().into_owned(),
    ]
}

/// Whether the project's catalog holds the entry at `key` that a new plan names in `field`; the
/// refusal says which keys it does hold.
fn in_catalog(site: &crate::project::site::Site, field: &str, key: &str) -> Result<(), String> {
    use crate::planning::plan_choice;
    use crate::rules::catalog;
    use crate::rules::profile;
    let of = |catalog: &str| plan_choice::pick(site, catalog, Some(key)).map(|_| ());
    match field {
        "contract" => of(catalog::PLAN_CONTRACTS),
        "itemTemplate" => of(catalog::PLAN_ITEMS),
        _ => profile::read(site, key).map(|_| ()),
    }
}

/// Start a plan named `name` from the template, on the plan contract and plan item template the
/// request names by their keys, each left out the one in use, with the skills its coordinator works
/// with.
///
/// # Errors
/// The request is not one, a waiting plan has that name, no plugin, or the verb refused.
pub fn create(project: &Path, body: &Value) -> Result<Plan, PlansError> {
    let f = object(
        body,
        &["name", "contract", "itemTemplate", "profile", "skills"],
    )?;
    let name = line(f.get("name").ok_or(PlansError::Invalid)?)?
        .trim()
        .to_owned();
    if name.is_empty() {
        return Err(PlansError::Invalid);
    }
    let site = site(project)?;
    if crate::planning::plans::titled(&site, &name).is_some() {
        return Err(PlansError::Refused(Some(format!(
            "A plan called {name} is waiting already. Open that one, or give the new one another name."
        ))));
    }
    let mut args = base("plan-new", project);
    args.extend(["--name".to_owned(), name.clone()]);
    for (field, flag) in [
        ("contract", "--contract"),
        ("itemTemplate", "--item-template"),
        ("profile", "--profile"),
    ] {
        match f.get(field) {
            None | Some(Value::Null) => {}
            Some(v) => {
                let key = line(v)?;
                in_catalog(&site, field, &key).map_err(|why| PlansError::Refused(Some(why)))?;
                args.extend([flag.to_owned(), key]);
            }
        }
    }
    if let Some(skills) = f.get("skills").and_then(skill_words).transpose()? {
        args.extend(["--skills".to_owned(), skills]);
    }
    run(project, &args)?;
    plan(project, &key_of(&site, &name)?).map_err(|_| PlansError::Refused(None))
}

/// The words a plan's line switches the skills `v` lists on with; `None` for no skills.
fn skill_words(v: &Value) -> Option<Result<String, PlansError>> {
    use nightshift_domain::assignment::Assignment;
    let listed = match v {
        Value::Null => return None,
        Value::Array(listed) if listed.is_empty() => return None,
        Value::Array(listed) => listed,
        _ => return Some(Err(PlansError::Invalid)),
    };
    let on: Vec<Value> = listed
        .iter()
        .map(|s| json!({ "source": s["source"], "key": s["key"], "on": true }))
        .collect();
    let said = Assignment::from_json(&json!({ "skills": on }));
    Some(said.map(|a| a.to_string()).map_err(|_| PlansError::Invalid))
}

/// The key of the waiting plan just written under the title `name`.
fn key_of(site: &crate::project::site::Site, name: &str) -> Result<String, PlansError> {
    crate::planning::plans::taking(site, name)
        .map(|w| w.key)
        .ok_or(PlansError::Refused(None))
}

/// What the verbs call the plan a person named `name` for something to go into. A new plan whose
/// name is another plan's folder is started first: by that name a verb would take the other one.
pub(super) fn destination(project: &Path, name: &str) -> Result<String, PlansError> {
    use crate::planning::plans::{taking, titled};
    let site = site(project)?;
    if titled(&site, name).is_some() || taking(&site, name).is_none() {
        return Ok(name.to_owned());
    }
    let mut args = base("plan-new", project);
    args.extend(["--name".to_owned(), name.to_owned()]);
    run(project, &args)?;
    key_of(&site, name)
}

/// What was done with a whole plan, or with where one of its items is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Managed {
    /// The plan is under this key now, or a second one is.
    Under(String),
    /// It is gone, and these drafts hold its open items.
    Deleted(Vec<String>),
    /// The item is in the plan with this key.
    Item(String),
}

/// Rename, duplicate or delete the waiting plan `key`, or move or copy one of its items into
/// another plan, by `ns plan` and `ns plan-item`.
///
/// # Errors
/// The request is not one, no plugin, or the verb refused.
pub fn manage(project: &Path, key: &str, body: &Value) -> Result<Managed, PlansError> {
    let f = object(body, &["op", "name", "keepItems", "item", "to", "copy"])?;
    let word = |name: &str| {
        f.get(name)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|w| !w.is_empty() && !w.contains(['\n', '\r']))
            .map(str::to_owned)
            .ok_or(PlansError::Invalid)
    };
    let flag = |name: &str| f.get(name).and_then(Value::as_bool).unwrap_or(false);
    let said = |args: &[String]| verbs::run_accepted(project, args, &[], |c| c == 0);
    let op = word("op")?;
    match op.as_str() {
        "rename" | "duplicate" => {
            let name = word("name")?;
            let mut args = base("plan", project);
            args.extend([op, key.to_owned(), "--to".to_owned(), name.clone()]);
            said(&args)?;
            Ok(Managed::Under(key_of(&site(project)?, &name)?))
        }
        "delete" => {
            let mut args = base("plan", project);
            args.extend([op, key.to_owned()]);
            if flag("keepItems") {
                args.push("--drafts".to_owned());
            }
            let kept = said(&args)?
                .lines()
                .filter_map(|l| l.strip_prefix("draft ")?.split(' ').next())
                .map(str::to_owned)
                .collect();
            Ok(Managed::Deleted(kept))
        }
        "item" => {
            let item = plan_edits::item(f, &assign_ids(project, key)?)?;
            let to = destination(project, &word("to")?)?;
            let mut args = base("plan-item", project);
            args.extend([item, "--from".to_owned(), key.to_owned()]);
            args.extend(["--to".to_owned(), to.clone()]);
            if flag("copy") {
                args.push("--copy".to_owned());
            }
            said(&args)?;
            Ok(Managed::Item(key_of(&site(project)?, &to)?))
        }
        _ => Err(PlansError::Invalid),
    }
}
