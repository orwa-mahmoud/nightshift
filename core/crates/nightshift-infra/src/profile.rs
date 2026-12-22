//! Profiles: entries of the `profiles` catalog, each naming one plan item, plan contract, receipt
//! and morning report by key, and the permissions a shift runs with. A project chooses one at
//! `plan.profile` in its rules file, and a plan at the same place in its own rules file, which Start
//! moves into the shift. With none chosen, nothing changes: each catalog's entry at `recommended`
//! is the one in use, and the rules alone give the permissions.

use std::cell::Cell;
use std::fs;
use std::path::PathBuf;

use nightshift_domain::profile::{self, Profile};
use nightshift_domain::rules::{scan, Row};
use serde_json::{json, Map, Value};

use crate::catalog;
use crate::site::Site;

/// The catalog of profiles.
pub const PROFILES: &str = "profiles";
/// The profile Nightshift ships, which picks the shipped entry of each catalog.
pub const RECOMMENDED: &str = "recommended";
/// The rules block and field that name the profile chosen: the project's in its rules file, a
/// plan's in its own.
pub const BLOCK: &str = "plan";
pub const FIELD: &str = "profile";
/// The rule a person sets to choose a project's profile.
pub const RULE: &str = "plan.profile";

thread_local! {
    /// Set while a profile is being looked up for the rules, so the rules a catalog lookup reads
    /// on the way are read without one.
    static LOOKING_UP: Cell<bool> = const { Cell::new(false) };
}

/// The profile at `key` and the file it is read from.
///
/// # Errors
/// The catalog holds no profile at `key`, in words that name the ones it holds, or its file
/// cannot be read.
pub fn read(site: &Site, key: &str) -> Result<(PathBuf, Profile), String> {
    let Some(file) = catalog::entry_in_force(site, PROFILES, key) else {
        let held: Vec<String> = keys(site);
        return Err(if held.is_empty() {
            format!("the profiles catalog holds no profile {key}")
        } else {
            format!(
                "the profiles catalog has no profile {key}; it holds {}",
                held.join(", ")
            )
        });
    };
    let text = fs::read_to_string(&file).map_err(|e| {
        format!(
            "the profile {key} could not be read from {}: {e}",
            file.display()
        )
    })?;
    Ok((file, profile::read(&text)))
}

/// The keys of every profile the catalog holds for `site`, in its order.
#[must_use]
pub fn keys(site: &Site) -> Vec<String> {
    crate::plugin::root().map_or_else(Vec::new, |root| {
        catalog::index("ns profile", &root, Some(site), PROFILES)
            .into_iter()
            .map(|e| e.key)
            .collect()
    })
}

/// The profile a rules document chooses, when it names one.
#[must_use]
pub fn named_in(rules: &Map<String, Value>) -> Option<String> {
    rules
        .get(BLOCK)?
        .get(FIELD)?
        .as_str()
        .map(str::trim)
        .filter(|k| !k.is_empty())
        .map(str::to_owned)
}

/// The profile the project's rules choose, as every shift of the project reads them.
#[must_use]
pub fn of_project(site: &Site) -> Option<String> {
    let v = crate::prefs::pref_read_only(site, BLOCK, FIELD);
    let v = v.trim();
    (!v.is_empty() && v != "null").then(|| v.to_owned())
}

/// The profile chosen for the plan `plan`, else for the project; `None` when neither chooses one.
///
/// # Errors
/// The plan's own rules file cannot be read.
pub fn chosen(site: &Site, plan: Option<&str>) -> Result<Option<String>, String> {
    if let Some(plan) = plan {
        if let Some(file) = crate::plan_choice::rules_file(site, plan) {
            if let Some(key) = named_in(&crate::plan_choice::read_rules(&file)?) {
                return Ok(Some(key));
            }
        }
    }
    Ok(of_project(site))
}

/// The profile in force for the plan `plan`, else for the project, with its key; `None` when
/// neither chooses one.
///
/// # Errors
/// The profile chosen is not in the catalog, or a rules file or the profile cannot be read.
pub fn in_force(site: &Site, plan: Option<&str>) -> Result<Option<(String, Profile)>, String> {
    let Some(key) = chosen(site, plan)? else {
        return Ok(None);
    };
    let (_, found) = read(site, &key)?;
    Ok(Some((key, found)))
}

/// The key the profile in force picks in `catalog`; `None` when no profile is chosen or it picks
/// none there.
///
/// # Errors
/// As [`in_force`].
pub fn pick(site: &Site, plan: Option<&str>, catalog: &str) -> Result<Option<String>, String> {
    Ok(in_force(site, plan)?.and_then(|(_, p)| p.pick(catalog).map(str::to_owned)))
}

/// The key the project's profile picks in `catalog`, read from the effective rules, so a shift at
/// work answers with its own plan's profile first. A profile the catalog does not hold is said on
/// stderr under `prefix`, and answers nothing.
#[must_use]
pub fn project_pick(site: &Site, catalog: &str, prefix: &str) -> Option<String> {
    match pick(site, None, catalog) {
        Ok(found) => found,
        Err(why) => {
            eprintln!("{prefix}: {why}");
            None
        }
    }
}

/// The entry the project's profile picks in `catalog`, as [`project_pick`] reads it: its key, and
/// its file, `None` for a key that catalog does not hold.
#[must_use]
pub fn project_entry(
    site: &Site,
    catalog: &str,
    prefix: &str,
) -> Option<(String, Option<PathBuf>)> {
    let key = project_pick(site, catalog, prefix)?;
    let file = catalog::entry_in_force(site, catalog, &key);
    Some((key, file))
}

/// What the profile `key` says of the permission `category`: `allow` or `deny`; `None` when it leaves
/// it to the project's rules or cannot be read.
#[must_use]
pub fn permission(site: &Site, key: &str, category: &str) -> Option<&'static str> {
    let (_, profile) = read(site, key).ok()?;
    profile
        .permissions
        .iter()
        .find(|(named, _)| *named == category)
        .map(|(_, permission)| permission.word())
}

/// The category whose policy the setting `rule` is.
#[must_use]
pub fn category_of(rule: &str) -> Option<&str> {
    rule.strip_prefix("elevation.")?.strip_suffix(".policy")
}

/// The project's profile and what it says of the setting `rule`, when that is a permission it
/// decides, so the project's own value of it does not answer.
#[must_use]
pub fn decides(site: &Site, rule: &str) -> Option<(String, &'static str)> {
    let category = category_of(rule)?;
    let key = named_in(&crate::settings_view::project_rules(site).ok()?)?;
    let word = permission(site, &key, category)?;
    Some((key, word))
}

/// The rows the permissions of the profile `rows` choose add to the rules, as one `elevation`
/// block of policies; `None` when the rows choose no profile, it sets no permission, or it cannot
/// be read, which the next read of the profile reports. A lookup that reads the rules on its way
/// reads them without a profile.
#[must_use]
pub fn permission_rows(site: &Site, rows: &[Row]) -> Option<Vec<Row>> {
    if LOOKING_UP.with(Cell::get) {
        return None;
    }
    let key = rows
        .iter()
        .find(|r| r.p1 == BLOCK && r.p2 == FIELD && r.p3.is_empty())
        .map(|r| crate::rules_loader::json_text(&r.value))
        .filter(|k| !k.trim().is_empty())?;
    LOOKING_UP.with(|l| l.set(true));
    let found = read(site, key.trim());
    LOOKING_UP.with(|l| l.set(false));
    let (_, chosen) = found.ok()?;
    permission_layer(&chosen)
}

/// The rules rows the permissions of `profile` stand for: an `elevation` block with the policy of
/// each category it sets; `None` when it sets none.
#[must_use]
pub fn permission_layer(profile: &Profile) -> Option<Vec<Row>> {
    if profile.permissions.is_empty() {
        return None;
    }
    let block: Map<String, Value> = profile
        .permissions
        .iter()
        .map(|(category, p)| ((*category).to_owned(), json!({ "policy": p.word() })))
        .collect();
    scan(&json!({ "elevation": block }).to_string()).ok()
}

#[cfg(test)]
mod tests {
    use nightshift_domain::rules::{overlay, scan, Row};

    use super::permission_layer;

    fn policy(rows: &[Row], category: &str) -> Option<String> {
        rows.iter()
            .find(|r| r.p1 == "elevation" && r.p2 == category && r.p3 == "policy")
            .map(|r| crate::rules_loader::json_text(&r.value))
    }

    #[test]
    fn a_profile_answers_over_the_project_and_under_the_shift() {
        let profile = nightshift_domain::profile::read(
            "# P\n\nPlan item: a\nPlan contract: a\nReceipt: a\nMorning report: a\nSudo: deny\nDaemons: project\n",
        );
        let layer = permission_layer(&profile).expect("it sets sudo");
        let project = scan(
            r#"{"elevation": {"sudo": {"policy": "allow", "pattern": "sudo"}, "daemons": {"policy": "deny"}}}"#,
        )
        .expect("rules");
        let with = overlay(&layer, &project);
        assert_eq!(policy(&with, "sudo").as_deref(), Some("deny"));
        assert_eq!(
            policy(&with, "daemons").as_deref(),
            Some("deny"),
            "project leaves the rules' own"
        );
        assert!(
            with.iter().any(|r| r.p2 == "sudo" && r.p3 == "pattern"),
            "the rules' pattern stays"
        );
        let shift = scan(r#"{"elevation": {"sudo": {"policy": "allow"}}}"#).expect("rules");
        assert_eq!(
            policy(&overlay(&shift, &with), "sudo").as_deref(),
            Some("allow")
        );
    }

    #[test]
    fn a_profile_that_leaves_every_permission_to_the_project_adds_nothing() {
        let profile = nightshift_domain::profile::read("# P\n\nSudo: project\n");
        assert_eq!(permission_layer(&profile), None);
    }
}
