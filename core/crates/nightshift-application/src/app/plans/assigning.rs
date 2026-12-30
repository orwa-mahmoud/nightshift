//! Who works a plan's items: the agent of one item or of a role, and the ids the items need for it.

use crate::system::lock::SHORT_WAIT;
use std::path::Path;

use nightshift_domain::assignment_places;
use nightshift_domain::line_ends::one_line;
use nightshift_domain::plan_records::Plan;
use nightshift_domain::punch::is_item_id;
use nightshift_domain::review_limits::Limits;
use nightshift_domain::reviewers::Agreement;
use nightshift_domain::worker_seats::{Role, NOBODY};
use serde_json::{Map, Value};

use super::{base, list_file, object, plan, plans, run, site, PlansError};
use crate::app::records::list_text;

pub(super) const ROLES: [&str; 3] = ["coordinator", "builder", "reviewer"];

/// What one line says of its agent, from its JSON form, in the words the line holds.
pub(in crate::app) fn assignment(v: &Value) -> Result<String, PlansError> {
    object(
        v,
        &["host", "model", "effort", "character", "skills", "unread"],
    )?;
    assignment_places::written_words(v).map_err(|_| PlansError::Invalid)
}

/// The words of a line that lists agents, from the list's JSON form.
fn list(v: &Value) -> Result<String, PlansError> {
    let entries = v.as_array().ok_or(PlansError::Invalid)?;
    let words = entries
        .iter()
        .map(assignment)
        .collect::<Result<Vec<_>, _>>()?;
    Ok(words.join("; "))
}

/// The most rounds of review, from their JSON form: `soft` and `hard`, each a number or null.
fn rounds(v: &Value) -> Result<Limits, PlansError> {
    let limits = object(v, &["soft", "hard"])?;
    let of = |name: &str| match limits.get(name) {
        None | Some(Value::Null) => Ok(None),
        Some(n) => n
            .as_u64()
            .and_then(|n| u32::try_from(n).ok())
            .map(Some)
            .ok_or(PlansError::Invalid),
    };
    Limits::new(of("soft")?, of("hard")?).ok_or(PlansError::Invalid)
}

/// The words of a line that names the Reviewers: a list of agents, or nobody.
fn reviewers(v: &Value) -> Result<String, PlansError> {
    match v.as_str() {
        Some(NOBODY) => Ok(NOBODY.to_owned()),
        _ => list(v),
    }
}

/// The words of a way Reviewers agree, from its key.
fn agreement(v: &Value) -> Result<String, PlansError> {
    v.as_str()
        .and_then(Agreement::from_key)
        .map(|way| way.words().to_owned())
        .ok_or(PlansError::Invalid)
}

/// A message to the Reviewers, on one line.
fn message(v: &Value) -> Result<String, PlansError> {
    v.as_str().map(one_line).ok_or(PlansError::Invalid)
}

/// How the words of a line are made from its field's JSON form.
type Says = fn(&Value) -> Result<String, PlansError>;

/// The fields that say who works an item, or every item, each with its line in the plan and how the
/// line's words are made.
const ROLE_LINES: [(&str, Role, Says); Role::ALL.len()] = [
    ("builder", Role::Builder, assignment),
    ("review", Role::Review, reviewers),
    ("reviewing", Role::Reviewing, agreement),
    ("reviewRounds", Role::ReviewRounds, |v| {
        rounds(v).map(|limits| limits.to_string())
    }),
    ("reviewMessage", Role::ReviewMessage, message),
    ("fallback", Role::Fallback, list),
];

/// The names of the fields that say who works an item, or every item.
pub(in crate::app) const ROLE_FIELDS: [&str; Role::ALL.len()] = {
    let mut names = [""; Role::ALL.len()];
    let mut at = 0;
    while at < names.len() {
        names[at] = ROLE_LINES[at].0;
        at += 1;
    }
    names
};

/// The words of each role line that the [`ROLE_FIELDS`] of `f` set; empty for a line a null takes off.
pub(in crate::app) fn role_lines(
    f: &Map<String, Value>,
) -> Result<Vec<(Role, String)>, PlansError> {
    ROLE_LINES
        .iter()
        .filter_map(|(field, role, says)| f.get(*field).map(|v| (*role, says, v)))
        .map(|(role, says, v)| {
            let words = if v.is_null() { String::new() } else { says(v)? };
            Ok((role, words))
        })
        .collect()
}

/// Name who does a plan item's work: its Builder, its review and its fallbacks; a null clears a line.
///
/// # Errors
/// No such plan, the request is not one, no plugin, or the verb refused.
pub fn assign(project: &Path, key: &str, item: &str, body: &Value) -> Result<Plan, PlansError> {
    if plans(project)?.iter().all(|p| p.key != key) {
        return Err(PlansError::Refused(None));
    }
    if !is_item_id(item) {
        return Err(PlansError::Invalid);
    }
    let f = object(body, &ROLE_FIELDS)?;
    if f.is_empty() {
        return Err(PlansError::Invalid);
    }
    let mut args = base("agents", project);
    args.extend([
        "--plan".to_owned(),
        key.to_owned(),
        "--item".to_owned(),
        item.to_owned(),
    ]);
    for (role, words) in role_lines(f)? {
        args.extend([format!("--{}", role.word()), words]);
    }
    run(project, &args)?;
    plan(project, key).map_err(|_| PlansError::Refused(None))
}

/// Give every item of the plan `key` that has none its id, with the plugin's own id assignment:
/// a fresh id no list, archive or receipt of the project uses, written under the site lock.
/// Items that carry an id keep it, and every other line stays as it was.
///
/// # Errors
/// No such plan, the lock is busy, no free id was found, or the plan cannot be written.
pub fn assign_ids(project: &Path, key: &str) -> Result<Plan, PlansError> {
    let file = list_file(project, key)?;
    if plan(project, key).is_err() {
        return Err(PlansError::NotFound);
    }
    let site = site(project)?;
    let _held = site.hold(SHORT_WAIT).ok_or(PlansError::Refused(None))?;
    // Read again under the lock: the list may have changed while the lock was awaited.
    let Some(markdown) = list_text(&file)? else {
        return Err(PlansError::NotFound);
    };
    let need = nightshift_domain::punch::items_without_id(&markdown);
    if need > 0 {
        let mut taken: Vec<String> = nightshift_domain::punch::item_ids(&markdown);
        let mut fresh = Vec::with_capacity(need);
        for _ in 0..need {
            let id = crate::record::ids::fresh(&site, &taken).ok_or_else(|| {
                eprintln!(
                    "ns ui: no free item id was found for the plan {}",
                    file.display()
                );
                PlansError::Refused(None)
            })?;
            taken.push(id.clone());
            fresh.push(id);
        }
        let next = nightshift_domain::punch::assign_ids(&markdown, &fresh);
        crate::shift::punch_file::change(&file, &markdown, &next)
            .map_err(|e| PlansError::NotSaved(format!("{}: {e}", file.display())))?;
    }
    plan(project, key)
}
