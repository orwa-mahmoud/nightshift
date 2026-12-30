//! What a new plan starts from: who works by default, and the templates of the contract and the items.

use std::path::Path;

use crate::crew::cast;
use crate::project::site::Site;
use nightshift_domain::agent_identity::{Seat, SEAT_PARTS};
use nightshift_domain::assignment_places::Place;
use nightshift_domain::plan_records as records;
use serde_json::Value;

use super::assigning::ROLES;
use super::{base, folder, line, object, run, site, PlansError};
use crate::app::records::text;

/// Who works for a project where a plan names nobody.
pub struct AgentDefaults {
    /// The Coordinator, the Builder and the Reviewer its rules name.
    pub seats: [Seat; 3],
    /// The agents the project added, which can be a Builder and a Reviewer.
    pub added: Vec<String>,
}

/// The role defaults in the project's rules.
///
/// # Errors
/// The rules file cannot be read.
pub fn agent_defaults(project: &Path) -> Result<AgentDefaults, PlansError> {
    let rules = folder(project, "rules")?;
    let builder = cast::rules_role(Place::Builder);
    Ok(AgentDefaults {
        seats: records::role_defaults(text(&rules)?.as_deref()),
        added: Site::open(project, None)
            .map_or_default(|site| cast::added_for(&site.of_project(), builder)),
    })
}

/// The profiles a new plan can choose, each with the plan contract and plan item template it picks,
/// the skills and plan-room answers it holds, whether it holds anything for the plan, and the
/// project's marked as in use (the recommended one when the project chooses none).
fn profile_offers(site: &Site) -> Vec<Value> {
    use crate::rules::catalog::{PLAN_CONTRACTS, PLAN_ITEMS};
    use crate::rules::profile;
    let Some(root) = crate::installed::plugin::root() else {
        return Vec::new();
    };
    let in_use = profile::of_project(site).unwrap_or_else(|| profile::RECOMMENDED.to_owned());
    crate::rules::catalog::index("ns ui", &root, Some(site), profile::PROFILES)
        .into_iter()
        .map(|entry| {
            let picked = profile::as_chosen(site, &entry.key).unwrap_or_else(|why| {
                eprintln!("ns ui: the profile {} could not be read: {why}", entry.key);
                nightshift_domain::profile::Profile::default()
            });
            let own = profile::read(site, &entry.key).map_or_else(
                |why| {
                    eprintln!("ns ui: the profile {} could not be read: {why}", entry.key);
                    nightshift_domain::profile::Profile::default()
                },
                |(_, own)| own,
            );
            serde_json::json!({
                "key": entry.key,
                "title": entry.title,
                "inUse": entry.key == in_use,
                "contract": picked.pick(PLAN_CONTRACTS),
                "itemTemplate": picked.pick(PLAN_ITEMS),
                "skills": own
                    .skills_on()
                    .map(nightshift_domain::skill::SkillRef::to_json)
                    .collect::<Vec<_>>(),
                "brainstorming": own.brainstorming,
                "evidence": own.evidence.as_ref().map(|e| e.words.as_str()),
                "review": own.review.as_ref().map(|r| r.words.as_str()),
                "forPlan": own.for_plan(),
            })
        })
        .collect()
}

/// What a new plan can start from: each plan contract, as the plan takes it, and each plan item
/// template, by key and title, the one in use marked.
///
/// # Errors
/// The layout table cannot be read, or an entry's file cannot.
pub fn templates(project: &Path) -> Result<Value, PlansError> {
    use crate::rules::catalog::{PLAN_CONTRACTS, PLAN_ITEMS};
    let site = site(project)?;
    let listed = |catalog: &str, as_planned: bool| -> Result<Vec<Value>, PlansError> {
        crate::planning::plan_choice::offers(&site, catalog)
            .into_iter()
            .map(|offer| {
                let entry = text(&offer.file)?.unwrap_or_default();
                let shown = if as_planned {
                    nightshift_domain::plan::contract_text(&entry)
                } else {
                    entry
                };
                Ok(serde_json::json!({
                    "key": offer.key,
                    "title": offer.title,
                    "text": shown,
                    "inUse": offer.chosen,
                }))
            })
            .collect()
    };
    Ok(serde_json::json!({
        "contracts": listed(PLAN_CONTRACTS, true)?,
        "items": listed(PLAN_ITEMS, false)?,
        "profiles": profile_offers(&site),
    }))
}

/// Set a role's default host, connection, model or effort.
///
/// # Errors
/// The request is not one, no plugin, or the verb refused.
pub fn set_agent_defaults(project: &Path, body: &Value) -> Result<AgentDefaults, PlansError> {
    let f = object(body, &["role", "host", "connection", "model", "effort"])?;
    let role = f
        .get("role")
        .and_then(Value::as_str)
        .filter(|r| ROLES.contains(r))
        .ok_or(PlansError::Invalid)?;
    let mut args = base("agents", project);
    args.extend(["--role".to_owned(), role.to_owned()]);
    let mut named = false;
    for key in SEAT_PARTS {
        if let Some(v) = f.get(key) {
            args.extend([format!("--{key}"), line(v)?]);
            named = true;
        }
    }
    if !named {
        return Err(PlansError::Invalid);
    }
    run(project, &args)?;
    agent_defaults(project)
}
