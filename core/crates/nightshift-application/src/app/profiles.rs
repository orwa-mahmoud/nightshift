//! Which profile each project chooses, and choosing one for a project. A profile itself is an entry
//! of the profiles catalog, made and changed like any other; the choice is `plan.profile` in the
//! project's own rules file.

use std::path::Path;

use serde_json::{json, Value};

use crate::filing::archive;
use crate::project::site::Site;
use crate::project::workspace::workspace_root;
use crate::rules::catalog::{self, Entry};
use crate::rules::owner_request;
use crate::rules::profile;
use crate::rules::profile_review::{self, Kind, Tick};
use crate::rules::rule_change::{self, Scope};
use nightshift_domain::owner_request::{Change, Proposal};

use super::catalogs::{self, CatalogsError};
use super::contract::value;
use super::plans::IN_THE_APP;
use super::{plugin, projects};

fn site(project: &Path) -> Result<Site, CatalogsError> {
    let workspace = workspace_root(project).map_err(|_| CatalogsError::NotFound)?;
    Site::open(&workspace, None)
        .map(|site| site.of_project())
        .map_err(|e| CatalogsError::Unreadable(e.to_string()))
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
    let held = catalog::survey(plugin, Some(site), profile::PROFILES);
    held.tree
        .entries
        .iter()
        .filter(|e| held.is_projects(e))
        .map(|e| e.key.clone())
        .collect()
}

/// Every ready project with the profile its rules choose, `null` for none, and the profiles its
/// own catalog holds.
///
/// # Errors
/// No plugin copy is installed, or the project list cannot be read.
pub fn uses() -> Result<Value, CatalogsError> {
    let installed = plugin::found().map_err(CatalogsError::NoCopy)?;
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

/// The entry in force at `key` of the catalog `name` for `site`, when it is the person's own.
fn persons_entry(plugin: &Path, site: &Site, name: &str, key: &str) -> Option<Entry> {
    let held = catalog::survey(plugin, Some(site), name);
    let entry = held.tree.entries.iter().find(|e| e.key == key)?;
    held.is_persons(entry).then(|| entry.clone())
}

/// Whether what the project's team keeps in the catalog `name` reaches others through Git.
fn reaches_others(site: &Site, name: &str) -> bool {
    site.path(&format!("catalog-{name}"))
        .is_some_and(|dir| archive::shares(site, &dir.join("entry.md")))
}

/// What teammates lack of the profile at `key`, each by its catalog: the templates and checks it
/// names that are in the person's own folder alone, then the profile itself. Nothing when the
/// profile is not the person's own, or when a copy in the project would not reach anybody.
///
/// A template of the person's that stands at a shipped key is left out: a copy of it would change
/// every shift of the project, whatever profile it takes.
fn only_persons(
    plugin: &Path,
    site: &Site,
    key: &str,
) -> Result<Vec<(&'static str, Entry)>, CatalogsError> {
    let Some(own) = persons_entry(plugin, site, profile::PROFILES, key) else {
        return Ok(Vec::new());
    };
    if !reaches_others(site, profile::PROFILES) {
        return Ok(Vec::new());
    }
    let (_, profile) = profile::read(site, key).map_err(CatalogsError::Unreadable)?;
    let mut lacking: Vec<_> = profile
        .picks
        .iter()
        .filter(|(name, _)| reaches_others(site, name))
        .filter_map(|(name, picked)| Some((*name, persons_entry(plugin, site, name, picked)?)))
        .filter(|(_, e)| e.replaced.is_empty())
        .collect();
    lacking.push((profile::PROFILES, own));
    Ok(lacking)
}

fn lacking_json(lacking: &[(&str, Entry)]) -> Value {
    let each: Vec<Value> = lacking
        .iter()
        .map(|(name, e)| json!({ "catalog": name, "key": e.key, "title": e.title }))
        .collect();
    json!({ "teammatesLack": each })
}

/// What the project's teammates lack of the profile at `key`: a `ProfileReach`.
///
/// # Errors
/// No plugin copy is installed, or the project or the profile cannot be read.
pub fn reach(project: &Path, key: &str) -> Result<Value, CatalogsError> {
    let installed = plugin::found().map_err(CatalogsError::NoCopy)?;
    Ok(lacking_json(&only_persons(
        &installed.root,
        &site(project)?,
        key,
    )?))
}

/// Copies to the project what its teammates lack of the profile `body` names
/// (`{ "profile": "<key>" }`), and answers as [`reach`] does then. The profile goes last, so a copy
/// that stopped part way is offered again.
///
/// # Errors
/// The request is not one, or a copy was refused.
pub fn give(project: &Path, body: &Value) -> Result<Value, CatalogsError> {
    let key = body
        .get("profile")
        .and_then(Value::as_str)
        .ok_or_else(|| CatalogsError::Invalid("profile is the key of a profile".to_owned()))?;
    let installed = plugin::found().map_err(CatalogsError::NoCopy)?;
    for (name, e) in only_persons(&installed.root, &site(project)?, key)? {
        let copy = json!({
            "action": value("CATALOG_ACTIONS", "copy"),
            "scope": value("CATALOG_SCOPES", "team"),
            "key": e.key,
        });
        catalogs::change(Some(project), name, &copy)?;
    }
    reach(project, key)
}

/// What applying the profile `key` would change. `project` is `None` for every project the person keeps.
///
/// # Errors
/// The profile key is empty, or a project or a copy cannot be read.
pub fn review(project: Option<&Path>, key: &str) -> Result<Value, CatalogsError> {
    if key.trim().is_empty() {
        return Err(CatalogsError::Invalid(
            "key is the profile to review".to_owned(),
        ));
    }
    profile_review::review(key, project, project.is_none())
        .map(|review| review.json())
        .map_err(CatalogsError::Unreadable)
}

/// Apply the profile `body` names to the targets the owner ticked. A running shift needs the
/// person's click. Answers the review as it now stands.
///
/// # Errors
/// The request is not one, a target is not listed, a shift has ended, or the click is missing.
pub fn apply(
    project: Option<&Path>,
    key: &str,
    body: &Value,
    by_person: bool,
) -> Result<Value, CatalogsError> {
    if key.trim().is_empty() {
        return Err(CatalogsError::Invalid(
            "key is the profile to apply".to_owned(),
        ));
    }
    let ticks = ticks_of(body, project.is_none())?;
    let person = project.is_none();
    let running = profile_review::running_ticks(key, &ticks, project, person)
        .map_err(CatalogsError::Unreadable)?;
    if !running.is_empty() && !by_person {
        return Err(CatalogsError::Refused {
            reason: value("CATALOG_REFUSALS", "refused").to_owned(),
            detail: "applying a profile to a running shift needs the owner's click".to_owned(),
        });
    }
    if by_person {
        for target in &running {
            let asked = Proposal {
                change: Change::Profile {
                    profile: key.to_owned(),
                    shift: target.id.clone(),
                },
                from: target.id.clone(),
                to: key.to_owned(),
                settled: false,
            };
            let site = site(&target.project)?;
            owner_request::clicked(&site, &asked.change, "the owner applied it in the app")
                .map_err(|e| CatalogsError::Unreadable(e.to_string()))?;
        }
    }
    profile_review::apply(key, &ticks, project, person)
        .map(|review| review.json())
        .map_err(|why| CatalogsError::Refused {
            reason: value("CATALOG_REFUSALS", "refused").to_owned(),
            detail: why,
        })
}

fn ticks_of(body: &Value, person: bool) -> Result<Vec<Tick>, CatalogsError> {
    let rows = body
        .get("targets")
        .and_then(Value::as_array)
        .ok_or_else(|| CatalogsError::Invalid("targets lists what the owner ticked".to_owned()))?;
    let mut ticks = Vec::new();
    for row in rows {
        let kind = row
            .get("kind")
            .and_then(Value::as_str)
            .and_then(Kind::named)
            .ok_or_else(|| {
                CatalogsError::Invalid(
                    "each target is a plan, a running shift or a paused shift".to_owned(),
                )
            })?;
        let id = row
            .get("id")
            .and_then(Value::as_str)
            .filter(|id| !id.is_empty())
            .ok_or_else(|| {
                CatalogsError::Invalid("each target names its plan or shift".to_owned())
            })?
            .to_owned();
        let project = match row.get("projectId").and_then(Value::as_str) {
            Some(id) => Some(
                projects::by_id(id)
                    .map_err(CatalogsError::Unreadable)?
                    .ok_or(CatalogsError::NotFound)?
                    .path
                    .into(),
            ),
            None if person => {
                return Err(CatalogsError::Invalid(
                    "each target names its project".to_owned(),
                ));
            }
            None => None,
        };
        ticks.push(Tick { project, kind, id });
    }
    Ok(ticks)
}
