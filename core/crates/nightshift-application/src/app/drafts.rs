//! A project's drafts and ideas, the orders Hunt left for later, and the labels a record can carry.
//! Every change runs `ns draft`, so the app, a person and an agent change the same files one way.

use std::path::Path;

use nightshift_domain::draft::{Draft, State};
use nightshift_domain::punch::is_item_id as is_id;
use nightshift_domain::work_order::{self, WorkOrder};
use nightshift_infra::labels::{Labels, PRIORITIES, TAGS};
use nightshift_infra::site::Site;
use serde_json::{Map, Value};

use super::plans::{base, line, object, PlansError};
use super::records::relative;
use super::verbs;

/// A draft with its file, relative to the project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed {
    pub draft: Draft,
    pub path: String,
}

/// What waits in a project's staging besides its plans.
pub struct Waiting {
    /// The open ones in the order their page lists them, then the planned and the dropped, the
    /// newest first.
    pub drafts: Vec<Listed>,
    pub orders: Vec<WorkOrder>,
    /// The orders' file, relative to the project.
    pub orders_path: String,
}

fn site(project: &Path) -> Result<Site, PlansError> {
    Site::open(project, None).map_err(|e| PlansError::Unreadable(format!("{e:?}")))
}

/// The project's drafts, ideas and parked orders.
///
/// # Errors
/// The project's records cannot be read.
pub fn waiting(project: &Path) -> Result<Waiting, PlansError> {
    let site = site(project)?;
    // Read what there is when the table cannot be moved just now; the next look moves it.
    if let Err(why) = nightshift_infra::drafts::settle(&site) {
        eprintln!("ns ui: what was typed in the drafting table stays there for now: {why}");
    }
    let listed = |kept: nightshift_infra::drafts::Kept| Listed {
        path: relative(project, &kept.file),
        draft: kept.draft,
    };
    let mut drafts: Vec<Listed> = nightshift_infra::drafts::listed(&site)
        .into_iter()
        .map(listed)
        .collect();
    let mut closed: Vec<Listed> = nightshift_infra::drafts::all(&site)
        .into_iter()
        .map(listed)
        .filter(|d| d.draft.state != State::Open)
        .collect();
    closed.sort_by(|a, b| b.draft.created.cmp(&a.draft.created));
    drafts.extend(closed);
    let file = site.path("work-orders");
    let text = match &file {
        Some(file) => super::records::text(file)?.unwrap_or_default(),
        None => String::new(),
    };
    Ok(Waiting {
        drafts,
        orders: work_order::parked(&text),
        orders_path: file.map_or_default(|f| relative(project, &f)),
    })
}

/// The project's draft `id`.
///
/// # Errors
/// There is none, or the records cannot be read.
pub fn one(project: &Path, id: &str) -> Result<Listed, PlansError> {
    waiting(project)?
        .drafts
        .into_iter()
        .find(|d| d.draft.id == id)
        .ok_or(PlansError::NotFound)
}

/// The priorities and the tags a record of the project can carry, in their order.
///
/// # Errors
/// The project's records cannot be read.
pub fn labels(project: &Path) -> Result<(Labels, Labels), PlansError> {
    let site = site(project)?;
    Ok((
        Labels::of(Some(&site), PRIORITIES),
        Labels::of(Some(&site), TAGS),
    ))
}

/// A list of one-line words, joined the way the verb reads them.
pub(super) fn words(v: &Value) -> Result<String, PlansError> {
    let all = v.as_array().ok_or(PlansError::Invalid)?;
    let each = all.iter().map(line).collect::<Result<Vec<_>, _>>()?;
    if each.iter().any(|w| w.contains(',')) {
        return Err(PlansError::Invalid);
    }
    Ok(each.join(","))
}

/// The verb's flags for the fields a request names.
fn flags(fields: &Map<String, Value>) -> Result<Vec<String>, PlansError> {
    let mut out = Vec::new();
    for (key, value) in fields {
        let said = match key.as_str() {
            "tags" | "after" => words(value)?,
            "body" => value.as_str().ok_or(PlansError::Invalid)?.to_owned(),
            _ => line(value)?,
        };
        let flag = if key == "body" { "text" } else { key };
        out.extend([format!("--{flag}"), said]);
    }
    Ok(out)
}

const FIELDS: [&str; 6] = ["title", "kind", "body", "priority", "tags", "after"];

fn run(project: &Path, args: &[&str], more: Vec<String>) -> Result<String, PlansError> {
    let mut all = base("draft", project);
    all.extend(args.iter().map(|a| (*a).to_owned()));
    all.extend(more);
    Ok(verbs::run_accepted(project, &all, &[], |c| c == 0)?)
}

/// Refuse an `id` no draft can have, in words that name the drafts there are.
fn check_id(project: &Path, id: &str) -> Result<(), PlansError> {
    if is_id(id) {
        return Ok(());
    }
    nightshift_infra::drafts::named(&site(project)?, id)
        .map(drop)
        .map_err(|why| PlansError::Refused(Some(why)))
}

/// Write a draft or an idea.
///
/// # Errors
/// The request is not one, no plugin, or the verb refused.
pub fn create(project: &Path, body: &Value) -> Result<Listed, PlansError> {
    let fields = object(body, &FIELDS)?;
    if fields
        .get("title")
        .and_then(Value::as_str)
        .is_none_or(|t| t.trim().is_empty())
    {
        return Err(PlansError::Invalid);
    }
    let said = run(project, &["new"], flags(fields)?)?;
    let id = said
        .lines()
        .find_map(|l| l.strip_prefix("ok new ")?.split(' ').next())
        .unwrap_or_default();
    one(project, id)
}

/// Change the fields of the draft `id` a request names.
///
/// # Errors
/// The request is not one, no plugin, or the verb refused.
pub fn change(project: &Path, id: &str, body: &Value) -> Result<Listed, PlansError> {
    let fields = object(body, &FIELDS)?;
    if fields.is_empty() {
        return Err(PlansError::Invalid);
    }
    check_id(project, id)?;
    run(project, &["set", id], flags(fields)?)?;
    one(project, id)
}

/// Drop the draft `id` with a reason, or put it back on the list.
///
/// # Errors
/// The request is not one, no plugin, or the verb refused.
pub fn close(project: &Path, id: &str, body: &Value) -> Result<Listed, PlansError> {
    let fields = object(body, &["move", "reason"])?;
    let step = line(fields.get("move").ok_or(PlansError::Invalid)?)?;
    if !super::contract::list("DRAFT_MOVES").contains(&step) {
        return Err(PlansError::Invalid);
    }
    check_id(project, id)?;
    let reason = fields.get("reason").map(line).transpose()?;
    let more = reason
        .filter(|_| step == "drop")
        .map_or_default(|r| vec!["--reason".to_owned(), r]);
    run(project, &[&step, id], more)?;
    one(project, id)
}

/// Put drafts into a plan, in the order named, starting the plan when it is missing. Gives the
/// project's drafts as they then stand.
///
/// # Errors
/// The request is not one, no plugin, or the verb refused.
pub fn to_plan(project: &Path, body: &Value) -> Result<Waiting, PlansError> {
    let fields = object(body, &["drafts", "plan"])?;
    let ids = words(fields.get("drafts").ok_or(PlansError::Invalid)?)?;
    let plan = line(fields.get("plan").ok_or(PlansError::Invalid)?)?;
    if plan.trim().is_empty() || ids.is_empty() {
        return Err(PlansError::Invalid);
    }
    for id in ids.split(',') {
        check_id(project, id)?;
    }
    run(
        project,
        &["plan", &ids],
        vec![
            "--plan".to_owned(),
            super::plans::destination(project, plan.trim())?,
        ],
    )?;
    waiting(project)
}
