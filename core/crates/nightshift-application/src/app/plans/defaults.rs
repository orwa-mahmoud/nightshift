//! What a new plan starts from: who works by default, and the templates of the contract and the items.

use std::path::Path;

use nightshift_domain::assignment_places::Place;
use nightshift_domain::plan_records as records;
use nightshift_infra::cast;
use nightshift_infra::site::Site;
use serde_json::Value;

use super::assigning::ROLES;
use super::{base, folder, line, object, run, site, PlansError};
use crate::app::records::text;

/// Who works for a project where a plan names nobody.
pub struct AgentDefaults {
    /// The Coordinator, the Builder and the Reviewer its rules name.
    pub seats: [records::RoleSeat; 3],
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
        added: Site::open(project, None).map_or_default(|site| cast::added_for(&site, builder)),
    })
}

/// The profiles a new plan can choose, each with the plan contract and plan item template it picks,
/// the project's marked as in use (the recommended one when the project chooses none).
fn profile_offers(site: &Site) -> Vec<Value> {
    use nightshift_infra::catalog::{PLAN_CONTRACTS, PLAN_ITEMS};
    use nightshift_infra::profile;
    let Some(root) = nightshift_infra::plugin::root() else {
        return Vec::new();
    };
    let in_use = profile::of_project(site).unwrap_or_else(|| profile::RECOMMENDED.to_owned());
    nightshift_infra::catalog::index("ns ui", &root, Some(site), profile::PROFILES)
        .into_iter()
        .map(|entry| {
            let picked = std::fs::read_to_string(&entry.file).map_or_else(
                |e| {
                    eprintln!(
                        "ns ui: the profile {} could not be read from {}: {e}",
                        entry.key,
                        entry.file.display()
                    );
                    nightshift_domain::profile::Profile::default()
                },
                |text| nightshift_domain::profile::read(&text),
            );
            serde_json::json!({
                "key": entry.key,
                "title": entry.title,
                "inUse": entry.key == in_use,
                "contract": picked.pick(PLAN_CONTRACTS),
                "itemTemplate": picked.pick(PLAN_ITEMS),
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
    use nightshift_infra::catalog::{PLAN_CONTRACTS, PLAN_ITEMS};
    let site = site(project)?;
    let listed = |catalog: &str, as_planned: bool| -> Result<Vec<Value>, PlansError> {
        nightshift_infra::plan_choice::offers(&site, catalog)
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

/// Set a role's default host, model or effort.
///
/// # Errors
/// The request is not one, no plugin, or the verb refused.
pub fn set_agent_defaults(project: &Path, body: &Value) -> Result<AgentDefaults, PlansError> {
    let f = object(body, &["role", "host", "model", "effort"])?;
    let role = f
        .get("role")
        .and_then(Value::as_str)
        .filter(|r| ROLES.contains(r))
        .ok_or(PlansError::Invalid)?;
    let mut args = base("agents", project);
    args.extend(["--role".to_owned(), role.to_owned()]);
    let mut named = false;
    for key in ["host", "model", "effort"] {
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
