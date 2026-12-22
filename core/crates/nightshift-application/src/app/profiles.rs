//! Which profile each project chooses, and choosing one for a project. A profile itself is an entry
//! of the profiles catalog, made and changed like any other; the choice is `plan.profile` in the
//! project's own rules file.

use std::path::Path;

use serde_json::{json, Value};

use nightshift_infra::catalog;
use nightshift_infra::profile;
use nightshift_infra::rule_change::{self, Scope};
use nightshift_infra::site::Site;
use nightshift_infra::workspace::workspace_root;

use super::catalogs::{is_projects, CatalogsError};
use super::contract::value;
use super::plans::IN_THE_APP;
use super::{plugin, projects};

fn site(project: &Path) -> Result<Site, CatalogsError> {
    let workspace = workspace_root(project).map_err(|_| CatalogsError::NotFound)?;
    Site::open(&workspace, None).map_err(|e| CatalogsError::Unreadable(e.to_string()))
}

/// The profile the project's own rules file chooses; `None` when it chooses none.
fn chosen(site: &Site) -> Result<Option<String>, CatalogsError> {
    let held = rule_change::preview(site, profile::RULE, None, Scope::Project)
        .map_err(CatalogsError::Unreadable)?;
    Ok(held
        .old
        .as_ref()
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|k| !k.is_empty())
        .map(str::to_owned))
}

/// The keys at which the project's own folders answer for a profile, whatever the person or
/// Nightshift keeps there.
fn own(plugin: &Path, site: &Site) -> Vec<String> {
    catalog::survey(plugin, Some(site), profile::PROFILES)
        .tree
        .entries
        .into_iter()
        .filter(|e| is_projects(&e.source))
        .map(|e| e.key)
        .collect()
}

/// Every ready project with the profile its rules choose, `null` for none, and the profiles its
/// own catalog holds.
///
/// # Errors
/// No plugin copy is installed, or the project list cannot be read.
pub fn uses() -> Result<Value, CatalogsError> {
    let installed = plugin::locate().ok_or(CatalogsError::PluginMissing)?;
    let (_, all) = projects::list().map_err(CatalogsError::Unreadable)?;
    let mut out = Vec::new();
    for p in all
        .into_iter()
        .filter(|p| p.state == projects::State::Ready)
    {
        let read =
            site(Path::new(&p.path)).and_then(|s| Ok((chosen(&s)?, own(&installed.root, &s))));
        let (profile, own) = match read {
            Ok(read) => read,
            Err(e) => {
                eprintln!(
                    "ns ui: the profile of the project {} at {} could not be read: {e:?}",
                    p.id, p.path
                );
                (None, Vec::new())
            }
        };
        out.push(json!({ "id": p.id, "name": p.name, "profile": profile, "own": own }));
    }
    Ok(json!({ "projects": out }))
}

/// Chooses for the project the profile `body` names (`{ "profile": "<key>" }`), or with `null`
/// none, so each catalog's recommended entry and the project's own permissions are in use. A key
/// the profiles catalog does not hold is refused with the keys it holds.
///
/// # Errors
/// The request is not one, the profile is not in the catalog, or the rules refuse the change.
pub fn choose(project: &Path, body: &Value) -> Result<Value, CatalogsError> {
    let site = site(project)?;
    let wanted = match body.get("profile") {
        Some(Value::String(key)) if !key.trim().is_empty() => Some(key.trim().to_owned()),
        Some(Value::Null) => None,
        _ => {
            return Err(CatalogsError::Invalid(
                "profile is the key of a profile, or null for none".to_owned(),
            ))
        }
    };
    if let Some(key) = &wanted {
        profile::read(&site, key).map_err(CatalogsError::Invalid)?;
    }
    rule_change::change(
        &site,
        profile::RULE,
        wanted.as_deref(),
        Scope::Project,
        IN_THE_APP,
    )
    .map_err(|detail| CatalogsError::Refused {
        reason: value("CATALOG_REFUSALS", "refused").to_owned(),
        detail,
    })?;
    Ok(json!({ "profile": chosen(&site)? }))
}
